// SPDX-License-Identifier: Apache-2.0
//! The labelled set of the judge: its mix and rules, the report of the name-only judge, and the gate every judge version
//! passes on its recorded replies.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing, Pieces};
use ever_pinler_judge_model::kept;
use ever_pinler_judge_model::score::{Report, report};
use ever_pinler_judge_model::set::{Case, LabelState, Part, Set};
use ever_pinler_judge_model::{ModelJudge, NAMES_VERSION, Pinned, by_name_only};
use ever_pinler_model_api::{
    ChatReply, ChatRequest, Description, ModelChat, ModelClient, ModelInfo, Piece,
};
use ever_pinler_test_utils::{call_in, two_workspaces};
use ever_pinler_visibility_judge_api::{Judged, verdict_problems};
use serde::Deserialize;
use serde_json::{Value, json};

const SET: &str = include_str!("../../../../tests/judge-set/visibility/set.json");

/// The kinds of case, with the number of each the plan asks for.
const MIX: [(&str, usize); 6] = [
    ("common_word", 60),
    ("knows_nothing", 40),
    ("language", 80),
    ("plain", 120),
    ("same_name", 40),
    ("tone", 60),
];

const LANGUAGES: [&str; 8] = ["de", "es", "fr", "ja", "ko", "pt", "th", "zh"];

fn set() -> Set {
    Set::read(SET).expect("the set")
}

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/judge-set/visibility")
}

/// Whether a report is the one kept for its version; when it is not, it is written beside it to read and keep.
fn kept(made: &Report) -> bool {
    let path = folder()
        .join("reports")
        .join(format!("{}.json", made.judge_version));
    let mut written = serde_json::to_string_pretty(made).expect("the report");
    written.push('\n');
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    let same = kept.replace("\r\n", "\n") == written;
    if !same {
        let new = path.with_extension("json.new");
        std::fs::write(&new, &written).expect("the new report");
    }
    same
}

/// The problems of one case, each naming it.
fn problems_of(set: &Set, case: &Case) -> Vec<String> {
    let mut problems = Vec::new();
    let request = set.request(case);
    for label in &case.labels {
        let at = format!("{} {}", case.id, label.company);
        let named = label.state == LabelState::Named;
        if !set.companies.contains_key(&label.company) {
            problems.push(format!("{at}: no such company"));
        }
        if named != label.tone.is_some() {
            problems.push(format!(
                "{at}: a tone only and always where the answer speaks of it"
            ));
        }
        if label.recommended && !named {
            problems.push(format!("{at}: recommended without speaking of it"));
        }
        let unnamed = label.state == LabelState::NotNamed;
        if unnamed == label.evidence.is_some() {
            problems.push(format!("{at}: evidence on every label but not named"));
        }
        let asked = request
            .companies
            .iter()
            .find(|company| company.id == label.company);
        if unnamed == asked.is_some() {
            problems.push(format!("{at}: a candidate only where the answer names it"));
        }
        let held = |evidence: &String| {
            asked.is_some_and(|company| {
                company
                    .candidates
                    .iter()
                    .any(|candidate| candidate.text.contains(evidence.as_str()))
            })
        };
        if label
            .evidence
            .as_ref()
            .is_some_and(|evidence| !held(evidence))
        {
            problems.push(format!("{at}: the evidence in no passage of the company"));
        }
    }
    problems
}

#[test]
fn the_set_holds_the_mix_of_the_plan_and_every_label_keeps_its_rules() {
    let set = set();
    let mut kinds: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut languages: BTreeMap<&str, usize> = BTreeMap::new();
    let mut problems = Vec::new();
    for case in &set.answers {
        let (all, held_out) = kinds.entry(case.kind.as_str()).or_default();
        *all += 1;
        *held_out += usize::from(case.part == Part::HeldOut);
        if case.kind == "language" {
            *languages.entry(case.language.as_str()).or_default() += 1;
        }
        problems.extend(problems_of(&set, case));
    }
    let wanted: BTreeMap<&str, (usize, usize)> = MIX
        .into_iter()
        .map(|(kind, all)| (kind, (all, all / 4)))
        .collect();
    assert_eq!(kinds, wanted, "the mix, a quarter of each kind held out");
    let each: BTreeMap<&str, usize> = LANGUAGES
        .into_iter()
        .map(|language| (language, 10))
        .collect();
    assert_eq!(languages, each, "ten answers in each other language");
    let mut ids: Vec<&str> = set.answers.iter().map(|case| case.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), set.answers.len(), "a key per answer");
    let outside: Vec<&String> = set
        .companies
        .values()
        .flat_map(|company| company.domains.iter())
        .filter(|domain| !domain.to_ascii_lowercase().ends_with(".test"))
        .collect();
    assert_eq!(outside, Vec::<&String>::new(), "made-up domains only");
    assert_eq!(problems, Vec::<String>::new());
}

/// The verdicts of a judge on every answer of the set, by answer.
async fn ruled(judge: &ModelJudge, set: &Set) -> BTreeMap<String, Judged> {
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let mut judged = BTreeMap::new();
    for case in &set.answers {
        let request = set.request(case);
        let ruling = judge.rule(&call, &request).await.expect("a ruling");
        assert_eq!(
            verdict_problems(&request, &ruling.judged),
            Vec::<String>::new()
        );
        judged.insert(case.id.clone(), ruling.judged);
    }
    judged
}

#[test]
fn the_name_only_judge_is_measured_and_its_report_is_the_one_kept() {
    let set = set();
    let judged: BTreeMap<String, Judged> = set
        .answers
        .iter()
        .map(|case| (case.id.clone(), by_name_only(&set.request(case))))
        .collect();
    let made = report(&set, NAMES_VERSION, true, &judged);
    assert!(
        kept(&made),
        "the report differs from the one kept; read the .json.new beside it"
    );
    assert_eq!((made.answers, made.labels > made.answers), (100, true));
    let missed: Vec<&str> = made
        .figures
        .iter()
        .filter(|figure| !figure.met)
        .map(|figure| figure.name.as_str())
        .collect();
    assert!(
        missed.contains(&"falseMentions") && !made.met,
        "by name alone every other meaning counts as a mention: {missed:?}"
    );
}

/// How a stand-in model reads the answers of the set.
enum Reader {
    /// As the labels say, each verdict on the passage that holds the evidence.
    Labels(Set),
    /// Every company named, recommended and praised, on its first passage.
    Careless,
    /// The replies a model gave in a live run.
    Recorded(Vec<Recorded>),
}

/// One request of a live run and the reply the model gave.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Recorded {
    request: Value,
    reply: ChatReply,
}

/// The replies of one live run of the set.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Run {
    judge_version: String,
    part: String,
    model: Option<String>,
    replies: Vec<Recorded>,
}

struct StandIn {
    reader: Reader,
}

fn body(request: &ChatRequest) -> Value {
    let user = request.messages.last().expect("a message");
    serde_json::from_str(&user.content).expect("a JSON body")
}

fn verdicts(body: &Value, verdict: impl Fn(&Value) -> Value) -> ChatReply {
    let companies = body["companies"].as_array().expect("companies");
    let verdicts: Vec<Value> = companies.iter().map(verdict).collect();
    ChatReply::text(json!({ "verdicts": verdicts }).to_string())
}

fn as_labelled(set: &Set, body: &Value) -> ChatReply {
    let case = set
        .answers
        .iter()
        .find(|case| body["answer"] == case.text.as_str())
        .expect("an answer of the set");
    verdicts(body, |company| {
        let label = case
            .labels
            .iter()
            .find(|label| company["id"] == label.company.as_str())
            .expect("a label");
        let passages = company["passages"].as_array().expect("passages");
        let holds = |passage: &&Value| {
            let text = passage["text"].as_str().unwrap_or_default();
            label
                .evidence
                .as_ref()
                .is_some_and(|evidence| text.contains(evidence.as_str()))
        };
        let passage = passages.iter().find(holds).or(passages.first());
        json!({
            "company": label.company,
            "state": label.state,
            "recommended": label.recommended,
            "tone": label.tone,
            "state_confidence": 0.9,
            "tone_confidence": label.tone.map(|_| 0.8),
            "passage": passage.map(|passage| passage["number"].clone()),
        })
    })
}

fn careless(body: &Value) -> ChatReply {
    verdicts(body, |company| {
        json!({
            "company": company["id"],
            "state": "named",
            "recommended": true,
            "tone": "positive",
            "state_confidence": 0.9,
            "tone_confidence": 0.9,
            "passage": company["passages"][0]["number"],
        })
    })
}

#[async_trait]
impl ModelChat for StandIn {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Description> {
        Err(CallError::permanent(
            "not_recorded",
            "the stand-in only answers",
        ))
    }

    async fn complete(&self, _: &Call, request: ChatRequest) -> Answer<ChatReply> {
        let read = body(&request);
        match &self.reader {
            Reader::Labels(set) => Ok(as_labelled(set, &read)),
            Reader::Careless => Ok(careless(&read)),
            Reader::Recorded(replies) => replies
                .iter()
                .find(|one| one.request == read)
                .map(|one| one.reply.clone())
                .ok_or_else(|| {
                    CallError::permanent(
                        "not_recorded",
                        "the live run has no reply to this request",
                    )
                }),
        }
    }

    async fn stream(
        &self,
        call: &Call,
        request: ChatRequest,
        _: &mut dyn Pieces<Piece>,
    ) -> Answer<ChatReply> {
        self.complete(call, request).await
    }

    async fn models(&self, _: &Call, _: Nothing) -> Answer<Vec<ModelInfo>> {
        Ok(Vec::new())
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}

fn judge(reader: Reader, pinned: Pinned) -> ModelJudge {
    let chat: Arc<dyn ModelChat> = Arc::new(StandIn { reader });
    let client = ModelClient::new(Ok(chat)).expect("a client");
    ModelJudge::new(client, pinned)
}

fn made_up(model: &str) -> Pinned {
    Pinned {
        part: "ever.model.made-up".to_owned(),
        model: Some(model.to_owned()),
    }
}

#[tokio::test]
async fn a_reader_that_follows_the_labels_meets_every_target() {
    let set = set();
    let reader = judge(Reader::Labels(set.clone()), made_up("label-reader"));
    let judged = ruled(&reader, &set).await;
    let made = report(&set, reader.version(), false, &judged);
    let shares: Vec<(&str, f64)> = made
        .figures
        .iter()
        .map(|figure| (figure.name.as_str(), figure.value))
        .collect();
    let perfect: Vec<(&str, f64)> = shares
        .iter()
        .map(|(name, _)| {
            let none_wrong = ["falseMentions", "oppositeTones"].contains(name);
            (*name, if none_wrong { 0.0 } else { 1.0 })
        })
        .collect();
    assert_eq!(shares, perfect);
    assert!(made.met);
}

#[tokio::test]
async fn a_careless_reader_misses_the_targets_so_its_version_does_not_ship() {
    let set = set();
    let reader = judge(Reader::Careless, made_up("careless"));
    let judged = ruled(&reader, &set).await;
    let made = report(&set, reader.version(), false, &judged);
    let missed: Vec<&str> = made
        .figures
        .iter()
        .filter(|figure| !figure.met)
        .map(|figure| figure.name.as_str())
        .collect();
    assert_eq!(
        missed,
        [
            "stateAccuracy",
            "falseMentions",
            "recommendedF1",
            "toneExact",
            "oppositeTones",
            "passageHolds",
            "worstLanguage"
        ]
    );
    assert!(!made.met);
}

#[tokio::test]
async fn every_live_run_kept_meets_the_targets_with_the_report_kept() {
    let set = set();
    let runs = folder().join("recorded");
    let files =
        std::fs::read_dir(&runs).map_or_else(|_| Vec::new(), |found| found.flatten().collect());
    for file in files {
        let text = std::fs::read_to_string(file.path()).expect("a run");
        let run: Run = serde_json::from_str(&text).expect("a live run");
        let pinned = Pinned {
            part: run.part,
            model: run.model,
        };
        let replayed = judge(Reader::Recorded(run.replies), pinned);
        assert_eq!(
            replayed.version(),
            run.judge_version,
            "the run of this version"
        );
        let judged = ruled(&replayed, &set).await;
        let made = report(&set, replayed.version(), false, &judged);
        assert!(
            kept(&made),
            "the report of {} differs from the one kept",
            run.judge_version
        );
        assert!(made.met, "{} misses a target", run.judge_version);
    }
}

#[test]
fn every_report_file_is_kept_with_the_code() {
    let files = std::fs::read_dir(folder().join("reports")).expect("the reports");
    let mut written: Vec<String> = files
        .flatten()
        .filter_map(|file| file.file_name().into_string().ok())
        .filter_map(|name| name.strip_suffix(".json").map(str::to_owned))
        .collect();
    written.sort_unstable();
    let mut versions: Vec<String> = kept::kept()
        .into_iter()
        .map(|one| one.report.judge_version)
        .collect();
    versions.sort_unstable();
    assert_eq!(
        versions, written,
        "each report file read and listed in kept.rs"
    );
}
