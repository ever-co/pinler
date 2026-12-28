// SPDX-License-Identifier: Apache-2.0
//! Research runs: starting one with the right provider and its price, following it until it ends, and showing it.

use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::api::request_key;
use super::verbs::{self, RUNS};
use crate::args::Waiting;
use crate::base::client::{Client, REQUEST_KEY, Request};
use crate::base::failure::{Failure, Kind, Outcome};
use crate::base::screen::{Block, Report};
use crate::base::settings::SavedProject;
use crate::base::table::Table;
use crate::base::view::cell;
use crate::session::Session;

/// How often a run is asked about: soon at first, then less often.
const PAUSES: [u64; 4] = [1, 2, 3, 5];
/// A run that has not ended after this long is left to go on by itself.
const LONGEST: u64 = 30 * 60;
/// The sentence of the server when the month's runs are used up.
const MONTH_LIMIT: &str = "monthly metered-run limit";
/// The most observations a table shows.
const MOST_ROWS: usize = 25;

/// `pinler runs`: `show` and `follow` show a run as a run; the rest are verbs of the API.
pub(crate) fn command(session: &Session, words: &[String]) -> Outcome {
    let Some((first, rest)) = words.split_first() else {
        return verbs::run(session, "runs", RUNS, words);
    };
    let is_own = matches!(first.as_str(), "show" | "follow");
    if !is_own
        || rest
            .iter()
            .any(|word| word == "--help" || word == "--dry-run")
    {
        return verbs::run(session, "runs", RUNS, words);
    }
    let wanted = one_run(rest)?;
    let client = session.signed_in()?;
    let project = session.project(wanted.project.as_deref())?;
    let path = format!("/v1/projects/{}/runs/{}", project.id, wanted.id);
    let run = client.document(&Request::get(path))?;
    if first == "show" {
        return session.show(&report(&run));
    }
    let run = follow(session, client, run, &wanted.waiting)?;
    session.show(&report(&run))
}

/// What `runs show` and `runs follow` take.
struct OneRun {
    id: String,
    project: Option<String>,
    waiting: Waiting,
}

fn one_run(words: &[String]) -> Outcome<OneRun> {
    let mut wanted = OneRun {
        id: String::new(),
        project: None,
        waiting: Waiting::default(),
    };
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let mut value = || {
            let value = words.next().cloned();
            value.ok_or_else(|| Failure::usage(format!("{word} needs a value.")))
        };
        match word.as_str() {
            "--project" => wanted.project = Some(value()?),
            "--wait" => {
                let seconds = value()?
                    .parse()
                    .map_err(|_| Failure::usage("--wait takes seconds."))?;
                wanted.waiting.wait = Some(seconds);
            }
            _ if word.starts_with('-') => {
                return Err(Failure::usage(format!("This takes no {word}."))
                    .next("It takes the id of the run, --project and --wait."));
            }
            _ => wanted.id.clone_from(word),
        }
    }
    if wanted.id.is_empty() {
        return Err(Failure::usage("Which run? `pinler runs list` shows them."));
    }
    Ok(wanted)
}

/// A provider that can do a kind of research.
#[derive(Debug, Clone)]
pub(crate) struct Provider {
    /// Its id.
    pub(crate) id: String,
    /// Its name for people.
    pub(crate) name: String,
    /// Whether a run costs money.
    pub(crate) metered: bool,
    /// The names of the values its operation takes.
    pub(crate) fields: Vec<String>,
}

impl Provider {
    /// The name of the value that takes what a person typed: the one called so, or the first that looks like it.
    pub(crate) fn field(&self, preferred: &[&str]) -> String {
        let named = preferred
            .iter()
            .find(|name| self.fields.iter().any(|one| one == *name));
        let looks = || {
            let mut fields = self.fields.iter();
            fields.find(|one| preferred.iter().any(|name| one.contains(name)))
        };
        let found = named.map(|name| (*name).to_owned());
        let found = found.or_else(|| looks().cloned());
        found.unwrap_or_else(|| preferred.first().copied().unwrap_or_default().to_owned())
    }
}

/// The provider for a kind of research: the one asked for, or one that is set up, a free one first.
pub(crate) fn provider(
    client: &Client,
    capability: &str,
    wanted: Option<&str>,
) -> Outcome<Provider> {
    let listed = client.document(&Request::get("/v1/providers"))?;
    let listed = listed.as_array().cloned().unwrap_or_default();
    let able: Vec<Provider> = listed
        .iter()
        .filter_map(|one| fitting(one, capability))
        .collect();
    if let Some(wanted) = wanted {
        let mut found = able.iter().filter(|one| one.id == wanted);
        return found.next().cloned().ok_or_else(|| {
            Failure::new(
                Kind::Missing,
                format!("The provider `{wanted}` cannot do {capability} here."),
            )
            .next(format!("Providers that can: {}.", names(&able)))
        });
    }
    let free = able.iter().find(|one| !one.metered);
    free.or_else(|| able.first()).cloned().ok_or_else(|| {
        Failure::new(
            Kind::Missing,
            format!("No provider for {capability} is set up on this server."),
        )
        .next("An owner of the workspace connects one in the web app, under Settings, Providers.")
    })
}

fn fitting(provider: &Value, capability: &str) -> Option<Provider> {
    let text = |name: &str| provider.get(name).and_then(Value::as_str);
    let is_on = |name: &str| provider.get(name).and_then(Value::as_bool);
    let capabilities = provider.get("capabilities")?.as_array()?;
    let can = capabilities.iter().any(|one| one == capability);
    let is_ready = is_on("configured") == Some(true) && is_on("enabled") != Some(false);
    if !can || !is_ready {
        return None;
    }
    let operation = provider.pointer(&format!("/operations/{capability}"));
    let fields = operation.and_then(|one| one.get("fields")?.as_array().cloned());
    let fields = fields.unwrap_or_default();
    let fields = fields.iter().filter_map(|one| one.get("name")?.as_str());
    let metered = operation.and_then(|one| one.get("metered")?.as_bool());
    Some(Provider {
        id: text("id")?.to_owned(),
        name: text("name").unwrap_or_default().to_owned(),
        metered: metered.unwrap_or_default(),
        fields: fields.map(str::to_owned).collect(),
    })
}

fn names(providers: &[Provider]) -> String {
    if providers.is_empty() {
        return "none".to_owned();
    }
    let ids: Vec<&str> = providers.iter().map(|one| one.id.as_str()).collect();
    ids.join(", ")
}

/// What a set of runs asks for.
pub(crate) struct Planned<'a> {
    /// The project.
    pub(crate) project: &'a SavedProject,
    /// The provider.
    pub(crate) provider: &'a Provider,
    /// The kind of research.
    pub(crate) capability: &'a str,
    /// The values of each run.
    pub(crate) inputs: Vec<Value>,
}

/// Says what runs that cost money will cost and asks for a yes. Free runs start at once.
pub(crate) fn agree(session: &Session, client: &Client, planned: &Planned<'_>) -> Outcome {
    if !planned.provider.metered {
        return Ok(());
    }
    let count = planned.inputs.len();
    let first = planned.inputs.first().cloned().unwrap_or_default();
    let body = json!({
        "providerId": planned.provider.id,
        "capability": planned.capability,
        "input": first,
    });
    let path = format!("/v1/projects/{}/estimates", planned.project.id);
    let estimate = client.document(&Request::new(ureq::http::Method::POST, path).with_body(body));
    let price = estimate.ok().and_then(|one| price(&one, count));
    let runs = if count == 1 {
        "1 run".to_owned()
    } else {
        format!("{count} runs")
    };
    let price = price.map_or_else(
        || "The price is not known in advance.".to_owned(),
        |price| format!("They cost about {price}."),
    );
    let what = format!(
        "This starts {runs} with {} that count against your monthly limit. {price}",
        planned.provider.name
    );
    session.confirm(&what)
}

/// The price of `count` runs from an estimate, such as `0.01 to 0.03 USD`.
fn price(estimate: &Value, count: usize) -> Option<String> {
    let cost = estimate.get("cost")?;
    let currency = cost.get("currency")?.as_str()?;
    let edge = |name: &str| cost.get(name)?.as_f64();
    let times = f64::from(u32::try_from(count).ok()?);
    let (least, most) = (edge("minimum")? * times, edge("maximum")? * times);
    if (most - least).abs() < f64::EPSILON {
        return Some(format!("{most:.2} {currency}"));
    }
    Some(format!("{least:.2} to {most:.2} {currency}"))
}

/// Starts one run and gives it as the server answered.
pub(crate) fn start(client: &Client, planned: &Planned<'_>, input: &Value) -> Outcome<Value> {
    let body = json!({
        "providerId": planned.provider.id,
        "capability": planned.capability,
        "input": input,
    });
    let path = format!("/v1/projects/{}/runs", planned.project.id);
    let request = Request::new(ureq::http::Method::POST, path)
        .with_body(body)
        .header(REQUEST_KEY, request_key()?);
    client.document(&request)
}

/// Follows a run until it ends. A run that failed is a failure; the month's limit is a limit.
pub(crate) fn follow(
    session: &Session,
    client: &Client,
    run: Value,
    waiting: &Waiting,
) -> Outcome<Value> {
    let longest = Duration::from_secs(waiting.wait.unwrap_or(LONGEST));
    let began = Instant::now();
    let screen = session.screen();
    let mut run = run;
    let mut pauses = PAUSES.iter().copied().chain(std::iter::repeat(5));
    while !has_ended(&run) {
        let id = text(&run, "id");
        if began.elapsed() >= longest {
            screen.progress_ends();
            return Err(Failure::new(
                Kind::Limit,
                format!("The run {id} did not end in time. It goes on."),
            )
            .next(format!("Follow it with `pinler runs follow {id}`."))
            .with("runId", id));
        }
        let seconds = began.elapsed().as_secs();
        let state = text(&run, "status");
        screen.progress(&format!(
            "{} {state}, {seconds} s",
            text(&run, "capability")
        ));
        thread::sleep(Duration::from_secs(pauses.next().unwrap_or(5)));
        let path = format!("/v1/projects/{}/runs/{id}", text(&run, "projectId"));
        run = client.document(&Request::get(path))?;
    }
    screen.progress_ends();
    failed(&run).map_or(Ok(run), Err)
}

fn has_ended(run: &Value) -> bool {
    matches!(text(run, "status").as_str(), "completed" | "failed")
}

/// The failure of a run that failed.
pub(crate) fn failed(run: &Value) -> Option<Failure> {
    if text(run, "status") != "failed" {
        return None;
    }
    let reason = text(run, "error");
    let kind = if reason.contains(MONTH_LIMIT) {
        Kind::Limit
    } else {
        Kind::Run
    };
    let message = if reason.is_empty() {
        "The run failed.".to_owned()
    } else {
        reason
    };
    let failure = Failure::new(kind, message).with("run", run.clone());
    Some(match kind {
        Kind::Limit => failure.next("`pinler report usage` shows what is used this month."),
        _ => failure.next(format!(
            "`pinler runs show {}` shows the run.",
            text(run, "id")
        )),
    })
}

/// A member as text, empty when it is not there.
pub(crate) fn text(value: &Value, name: &str) -> String {
    value
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// A run for a person: its state, what to do, and what was seen.
pub(crate) fn report(run: &Value) -> Report {
    let mut report = Report::of(run.clone()).id(text(run, "id"));
    let cost = run.get("cost").filter(|cost| cost.is_object()).map(cell);
    report = report
        .heading(format!(
            "{} run {}",
            text(run, "capability"),
            text(run, "id")
        ))
        .facts([
            ("Status", text(run, "status")),
            ("Provider", text(run, "providerId")),
            ("Started", text(run, "createdAt")),
            ("Cost", cost.unwrap_or_else(|| "none".to_owned())),
        ]);
    let recommendations = list(run, "recommendations");
    if !recommendations.is_empty() {
        let mut table = Table::new(&["Priority", "What to do", "Why"]);
        for one in recommendations {
            let priority = text(one, "priority");
            table.row([priority, text(one, "title"), text(one, "reason")]);
        }
        report = report.heading("What to do").block(Block::Table(table));
    }
    let observations = list(run, "observations");
    if !observations.is_empty() {
        report = report
            .heading("What was seen")
            .block(Block::Table(observed(observations)));
    }
    if observations.len() > MOST_ROWS {
        let more = observations.len() - MOST_ROWS;
        report = report.line(format!("{more} more; `--json` shows them all."));
    }
    report
}

fn observed(observations: &[Value]) -> Table {
    let mut table = Table::new(&["Kind", "What", "Value", "Address"]);
    for one in observations.iter().take(MOST_ROWS) {
        let value = one.get("value").map_or_default(cell);
        table.row([
            text(one, "kind"),
            text(one, "label"),
            value,
            text(one, "url"),
        ]);
    }
    table
}

/// A list member, empty when it is not there.
pub(crate) fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value
        .get(name)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_free_provider_that_is_set_up_comes_first() {
        let listed = json!([
            { "id": "paid", "name": "Paid", "configured": true, "capabilities": ["rank"], "operations": { "rank": { "metered": true, "fields": [{ "name": "keyword" }] } } },
            { "id": "off", "name": "Off", "configured": false, "capabilities": ["rank"], "operations": {} },
            { "id": "free", "name": "Free", "configured": true, "capabilities": ["rank"], "operations": { "rank": { "metered": false, "fields": [] } } },
        ]);
        let able: Vec<Provider> = listed
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|one| fitting(one, "rank"))
            .collect();
        assert_eq!(names(&able), "paid, free");
        assert_eq!(able[0].field(&["keyword", "query"]), "keyword");
        assert_eq!(able[1].field(&["keyword", "query"]), "keyword");
    }

    #[test]
    fn the_price_of_several_runs_is_added_up() {
        let estimate = json!({ "cost": { "currency": "USD", "minimum": 0.002, "maximum": 0.01, "mean": 0.005 } });
        assert_eq!(price(&estimate, 3).as_deref(), Some("0.01 to 0.03 USD"));
        assert_eq!(price(&json!({ "cost": null }), 1), None);
    }

    #[test]
    fn the_month_limit_is_a_limit_and_other_failures_are_failures() {
        let limited = json!({ "id": "r", "status": "failed", "error": "The tenant monthly metered-run limit has been reached. No provider call was made." });
        assert_eq!(failed(&limited).map(|one| one.kind), Some(Kind::Limit));
        let broken = json!({ "id": "r", "status": "failed", "error": "The page did not answer." });
        assert_eq!(failed(&broken).map(|one| one.kind), Some(Kind::Run));
        assert!(failed(&json!({ "status": "completed" })).is_none());
    }
}
