// SPDX-License-Identifier: Apache-2.0
//! What a check decides against what the old check answered and wrote: `tests/golden/submissions/check-*.json`. The old
//! harness gave the reads as answers, so the decisions are run on them here; the module tests run the reads.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, write_json};
use ever_pinler_destination_api::{
    Answering, CheckAsked, ListingPage, PageState, ProductLink, Question, Receipt, Reply, Standing,
    Talk,
};
use ever_pinler_destinations::methods::{NOT_FOLLOWED, follows, known};
use ever_pinler_golden_cases::{Cases, cases};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_source_control_api::{Thread, ThreadIn};
use ever_pinler_submissions_api::ListingTerms;
use ever_pinler_test_utils::{call_in, two_workspaces};
use sea_orm::ActiveEnum;
use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::{Decision, Lost, NOT_SENT, Reading, decide, followed, followed_change, removal};
use crate::outside::fetched;
use crate::tables::kinds::State;

/// The moment of every old check.
const MOMENT: &str = "2026-12-15T09:00:00.000Z";
/// What the old check said of an entry that moved while it was checked.
const CHANGED: &str = "The submission changed meanwhile. Read it again.";
/// The profile the old check read: its name, the words a page names it by, and its addresses.
const NAME: &str = "Pg Bridge";
const ADDRESSES: [&str; 2] = ["pg-bridge.example.com", "github.com/example-org/pg-bridge"];

/// The sites of the destinations the old code shipped, by id.
static SITES: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    let folder =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packages/destinations/catalog");
    let mut files = Vec::new();
    json_files(&folder, &mut files);
    let mut sites = BTreeMap::new();
    for file in files {
        let text = fs::read_to_string(&file).unwrap_or_default();
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if let (Some(id), Some(url)) = (value["id"].as_str(), value["url"].as_str()) {
            sites.insert(id.to_owned(), url.to_owned());
        }
    }
    sites
});

fn json_files(folder: &Path, found: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            json_files(&path, found);
        } else if path.extension().is_some_and(|ending| ending == "json") {
            found.push(path);
        }
    }
}

fn state_of(row: &Value) -> State {
    let word = row["state"].as_str().unwrap_or_default().to_owned();
    State::try_from_value(&word).unwrap_or(State::Draft)
}

/// The receipt of the row. The old rows could keep a listing without its address, which the new columns cannot.
fn receipt_of(row: &Value) -> Option<Receipt> {
    let receipt = &row["receipt"];
    let kind = receipt["kind"].as_str()?.to_owned();
    let url = receipt["url"].as_str().unwrap_or_default().to_owned();
    let number = receipt["number"].as_u64();
    Some(Receipt { kind, url, number })
}

/// The detail of the latest event the old check found, when it found one.
fn recorded(situation: &Value) -> Option<Value> {
    let event = situation.get("lastEvent").filter(|event| !event.is_null());
    event.map(|event| event["detail"].clone())
}

/// What the old check answered and wrote, or its refusal.
struct Old<'a> {
    row: &'a Value,
    lost: bool,
    asked: Vec<Value>,
}

impl Old<'_> {
    fn answer(self, decision: &Decision) -> Result<Value, String> {
        let mut answer = self.row.as_object().cloned().unwrap_or_default();
        answer.remove("requestKey");
        let mut asked = self.asked;
        let from = self.row["state"].clone();
        let (values, event) = match decision {
            Decision::Noted(error) => {
                let values = json!({ "lastCheckedAt": MOMENT, "error": error });
                (values, None)
            }
            Decision::Moved {
                state,
                reason,
                url,
                reading,
            } => {
                let mut detail = Map::new();
                detail.insert("from".to_owned(), from.clone());
                detail.insert("reason".to_owned(), json!(reason));
                detail.insert("url".to_owned(), json!(url));
                write_reading(reading, &mut detail);
                let state = state.to_value();
                let values = json!({ "state": state, "lastCheckedAt": MOMENT, "error": null, "updatedAt": MOMENT });
                (values, Some(("checked", json!(state), detail)))
            }
            Decision::Linked { url, reading } => {
                let mut detail = Map::new();
                detail.insert("url".to_owned(), json!(url));
                write_reading(reading, &mut detail);
                let values = json!({ "lastCheckedAt": MOMENT, "error": null, "updatedAt": MOMENT });
                (values, Some(("linked", from.clone(), detail)))
            }
        };
        let mut writes = vec![json!({ "update": "submissions", "values": values })];
        if let Some((kind, state, detail)) = event {
            if self.lost {
                return Err(CHANGED.to_owned());
            }
            let values = json!({ "submissionId": self.row["id"], "kind": kind, "state": state, "detail": detail });
            writes.push(json!({ "insert": "submission_events", "values": values }));
        }
        if let Some(members) = values.as_object() {
            answer.extend(members.clone());
        }
        if decision.removes() {
            asked.push(old_removal(self.row, decision));
        }
        Ok(json!({ "answer": answer, "writes": writes, "asked": asked }))
    }
}

/// The old record of a lost listing, written from the new one.
fn old_removal(row: &Value, decision: &Decision) -> Value {
    let Decision::Moved { reason, url, .. } = decision else {
        return Value::Null;
    };
    let lost = Lost {
        project: ProjectId::from(uuid::Uuid::nil()),
        entry: row["id"].as_str().unwrap_or_default(),
        destination: row["destinationId"].as_str().unwrap_or_default(),
        url,
        reason: reason.as_deref().unwrap_or_default(),
    };
    let at = OffsetDateTime::parse(MOMENT, &Rfc3339).unwrap_or(OffsetDateTime::UNIX_EPOCH);
    let record = removal(lost, ever_pinler_research_api::RunId(uuid::Uuid::nil()), at);
    let observation = record.observations.first().map(|seen| json!(seen));
    json!({ "recordPinlerEvent": {
        "projectId": row["projectId"],
        "capability": record.capability,
        "seriesKey": record.series_key,
        "trigger": record.trigger,
        "observation": observation,
        "observedAt": MOMENT,
        "input": record.input,
    } })
}

/// Writes a reading into the detail of an event, as the old detail kept it.
fn write_reading(reading: &Reading, detail: &mut Map<String, Value>) {
    if let Some(link) = &reading.link {
        detail.insert("link".to_owned(), json!(link));
    }
    if let Some(indexable) = reading.indexable {
        detail.insert("indexable".to_owned(), Value::Bool(indexable));
    }
}

/// A page as the old harness gave it. A state the reader never gives counts as gone.
fn page_of(value: &Value) -> ListingPage {
    let state = match value["state"].as_str() {
        Some("found") => PageState::Found,
        Some("unreadable") => PageState::Unreadable,
        _ => PageState::Gone,
    };
    let link = value
        .get("link")
        .map(|link| serde_json::from_value::<ProductLink>(link.clone()).ok());
    ListingPage {
        state,
        mentions: value["mentions"].as_bool().unwrap_or(false),
        link,
        indexable: value.get("indexable").and_then(Value::as_bool),
    }
}

/// The old harness: it answers a read from the situation and keeps what was asked. The registry was a server of its own.
struct OldReads<'a> {
    situation: &'a Value,
    registry: Recorded,
    asked: Mutex<Vec<Value>>,
}

#[async_trait]
impl Answering for OldReads<'_> {
    async fn answer(&self, question: &Question) -> Answer<Reply> {
        let input = match question {
            Question::Get { url } => return Ok(fetched(&self.registry, url).await),
            Question::Call { input, .. } => input,
        };
        let (asked, reply) = if serde_json::from_value::<ThreadIn>(input.clone()).is_ok() {
            let thread = self.situation["thread"].clone();
            let thread: Option<Thread> = serde_json::from_value(thread).ok();
            (json!({ "thread": input }), write_json(&thread))
        } else {
            let page = page_of(&self.situation["page"]);
            (json!({ "page": input }), write_json(&page))
        };
        let mut kept = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        kept.push(asked);
        Ok(reply)
    }
}

/// Where the way in says the entry stands.
fn look(asked: &CheckAsked, reads: &OldReads<'_>, origin: &str) -> Result<Standing, String> {
    let method = known(follows(&asked.change, &asked.receipt), origin);
    let method = method.ok_or_else(|| "nothing follows the entry".to_owned())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let runtime = runtime.map_err(|error| error.to_string())?;
    let call = call_in(&two_workspaces()[0]);
    let talk = Talk::new(&*method, &call, reads);
    let standing = runtime.block_on(talk.check(asked));
    standing.map_err(|error| error.person.unwrap_or(error.log))
}

fn checked(row: &Value, situation: &Value, origin: Option<&str>) -> Result<Value, String> {
    let state = state_of(row);
    let receipt = receipt_of(row);
    if !followed(receipt.as_ref()).contains(&state) {
        return Err(NOT_SENT.to_owned());
    }
    let receipt = receipt.ok_or_else(|| NOT_FOLLOWED.to_owned())?;
    let destination = row["destinationId"].as_str().unwrap_or_default();
    let mut terms = vec![NAME.to_owned()];
    terms.extend(ADDRESSES.map(str::to_owned));
    let asked = CheckAsked {
        change: followed_change(&row["change"], destination),
        receipt,
        site: SITES.get(destination).cloned(),
        product: Some(ListingTerms {
            name: NAME.to_owned(),
            terms,
            addresses: ADDRESSES.map(str::to_owned).to_vec(),
        }),
        heard: Vec::new(),
    };
    let reads = OldReads {
        situation,
        registry: registry_of(&situation["pages"]),
        asked: Mutex::default(),
    };
    let standing = look(&asked, &reads, origin.unwrap_or_default())?;
    let recorded = recorded(situation);
    let decision = decide(state, &asked.receipt.url, standing, recorded.as_ref())?;
    let lost = situation["lost"].as_bool().unwrap_or(false);
    let asked = reads.asked.into_inner();
    let asked = asked.unwrap_or_else(PoisonError::into_inner);
    Old { row, lost, asked }.answer(&decision)
}

/// The registry as the old harness served it: an address with a body or a status, and no answer for any other.
fn registry_of(pages: &Value) -> Recorded {
    let pages = pages.as_object().cloned().unwrap_or_default();
    let exchanges: Vec<Value> = pages
        .iter()
        .map(|(url, page)| {
            let status = page["status"].as_u64().unwrap_or(200);
            let text = page["body"].as_str().unwrap_or_default();
            let answer = json!({ "status": status, "text": text });
            json!({ "name": url, "request": { "url": url }, "answer": answer })
        })
        .collect();
    let file = json!({ "exchanges": exchanges }).to_string();
    Recorded::from_files(&[&file]).refuse_unfitted()
}

/// The members of the old answer a check sets. The rest of the answer is the view of the entry, read as before.
const SET: [&str; 4] = ["state", "error", "lastCheckedAt", "updatedAt"];

/// What a check answered, reduced to what it decided: the members it set, its writes and its reads.
fn decided(output: &Value) -> Value {
    let answer = &output["answer"];
    let set: Map<String, Value> = SET
        .iter()
        .map(|member| ((*member).to_owned(), answer[*member].clone()))
        .collect();
    json!({ "answer": set, "writes": output["writes"], "asked": output["asked"] })
}

/// Runs every case of the file, without those `left_out` names, and compares the decisions and refusals.
fn compare(
    file: Cases<'_>,
    left_out: &[&str],
    run: impl Fn(&[Value]) -> Result<Value, String>,
) -> Result<(), String> {
    let whole: Value = serde_json::from_str(file.text).map_err(|error| error.to_string())?;
    let cases = whole["cases"].as_array().cloned().unwrap_or_default();
    let mut differ = Vec::new();
    let mut compared = 0;
    for case in cases {
        let note = case["note"].as_str().unwrap_or_default();
        if left_out.contains(&note) {
            continue;
        }
        compared += 1;
        let input = case["input"].as_array().cloned().unwrap_or_default();
        let new = run(&input);
        let same = match (&new, case.get("error")) {
            (Err(new), Some(old)) => old == new,
            (Ok(new), None) => decided(new) == decided(&case["output"]),
            _ => false,
        };
        if !same {
            let old = case
                .get("error")
                .map_or_else(|| decided(&case["output"]), Clone::clone);
            let new = new.map_or_else(Value::String, |new| decided(&new));
            differ.push(format!("{note}\n    old: {old}\n    new: {new}"));
        }
    }
    if compared == 0 {
        return Err(format!("{}: no case was compared", file.file));
    }
    if differ.is_empty() {
        return Ok(());
    }
    let shown = differ
        .iter()
        .take(4)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n  ");
    Err(format!(
        "{}: {} of {compared} differ\n  {shown}",
        file.file,
        differ.len()
    ))
}

fn pair(input: &[Value]) -> (Value, Value) {
    let first = input.first().cloned().unwrap_or(Value::Null);
    let second = input.get(1).cloned().unwrap_or(Value::Null);
    (first, second)
}

#[test]
fn a_sent_thread_is_checked_as_before() -> Result<(), String> {
    compare(cases!("submissions/check-thread"), &[], |input| {
        let (row, situation) = pair(input);
        checked(&row, &situation, None)
    })
}

#[test]
fn a_listing_page_is_checked_as_before() -> Result<(), String> {
    compare(cases!("submissions/check-listing-page"), &[], |input| {
        let (row, situation) = pair(input);
        checked(&row, &situation, None)
    })
}

/// The old check failed on an answer of the registry that is not JSON with the parser's own words and no status; the
/// new one answers 502 with the sentence of a failed registry, so that case is left out here.
#[test]
fn a_published_server_is_checked_as_before() -> Result<(), String> {
    let left_out = ["the registry answers something that is not JSON"];
    compare(cases!("submissions/check-registry"), &left_out, |input| {
        let (row, situation) = pair(input);
        let origin = input.get(2).and_then(Value::as_str);
        checked(&row, &situation, origin)
    })
}
