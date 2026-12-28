// SPDX-License-Identifier: Apache-2.0
//! What a change to the visibility of a project costs from then on, read from the server before the person is asked, in
//! the words of the app. A price the server does not give is never shown as nothing: then the question names none.

use serde_json::Value;
use ureq::http::Method;

use super::runs::list;
use crate::base::client::{Client, Request};
use crate::document::operation::Operation;

/// The days of a month in the projection of the server.
const DAYS_A_MONTH: u64 = 30;

/// What is known of the cost of a command before it runs.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Cost {
    /// The command is none of these, or the server gave no price.
    Unknown,
    /// It costs nothing.
    Nothing,
    /// What it costs, in sentences.
    Said(String),
}

/// How a command changes what a project pays for.
#[derive(Debug, PartialEq, Eq)]
enum Change {
    /// It costs what it did.
    None,
    /// This many prompts are asked every day from then on.
    Prompts(u64),
    /// The engines that are on change.
    Engines,
    /// A paused project is asked again.
    Resume,
    /// The names the answers are read for change.
    Names,
    /// The brand is saved: its names, and with them how the answers are read.
    Brand,
}

fn change(operation: &str, body: &Value) -> Option<Change> {
    match operation {
        "addVisibilityPrompt" | "addVisibilityVariant" => Some(Change::Prompts(1)),
        "pasteVisibilityPrompts" => {
            let lines = body.get("lines").and_then(Value::as_str)?;
            let written = lines.lines().filter(|line| !line.trim().is_empty()).count();
            Some(Change::Prompts(u64::try_from(written).ok()?))
        }
        "updateVisibilityPrompt" if body.get("enabled") == Some(&Value::Bool(true)) => {
            Some(Change::Prompts(1))
        }
        "updateVisibilityPrompt" => Some(Change::None),
        "saveVisibilityEngines" => Some(Change::Engines),
        "resumeVisibility" => Some(Change::Resume),
        "saveVisibilityCompany" | "mergeVisibilityCompanies" => Some(Change::Names),
        "saveVisibilityBrand" => Some(Change::Brand),
        _ => None,
    }
}

/// Works out what `request` costs from then on.
pub(crate) fn of(client: &Client, operation: &Operation, request: &Request) -> Cost {
    let body = request.body.as_ref().unwrap_or(&Value::Null);
    let Some(change) = change(&operation.name, body) else {
        return Cost::Unknown;
    };
    if change == Change::None {
        return Cost::Nothing;
    }
    let found = project(&request.path)
        .and_then(|project| read(client, &change, project, request.body.clone()))
        .and_then(|answer| said(&change, &answer, body));
    found.unwrap_or(Cost::Unknown)
}

/// The path of the visibility of the project a request is about.
fn project(path: &str) -> Option<&str> {
    const AREA: &str = "/visibility";
    let end = path.find(AREA)? + AREA.len();
    path.get(..end)
}

/// The engines of the project with their prices, or the projection of the engines that were chosen.
fn read(client: &Client, change: &Change, project: &str, body: Option<Value>) -> Option<Value> {
    let engines = format!("{project}/engines");
    let request = match (change, body) {
        (Change::Engines, Some(chosen)) => {
            Request::new(Method::POST, format!("{engines}/projection")).with_body(chosen)
        }
        _ => Request::get(engines),
    };
    client.document(&request).ok()
}

/// The sentences for a change, from what the server answered. None: it left out a number that counts.
fn said(change: &Change, answer: &Value, body: &Value) -> Option<Cost> {
    match change {
        Change::None => Some(Cost::Nothing),
        Change::Prompts(prompts) => {
            let daily = a_prompt(answer)?.checked_mul(*prompts)?;
            if daily == 0 {
                return Some(Cost::Nothing);
            }
            let asked = match prompts {
                1 => "this prompt".to_owned(),
                many => format!("each of these {many} prompts"),
            };
            Some(Cost::Said(format!(
                "Each engine that is on asks {asked} every day from now on. {}",
                about(daily)
            )))
        }
        Change::Engines => tracking(answer),
        Change::Resume => tracking(answer.get("projection")?),
        Change::Names => Some(match judge(answer)? {
            0 => Cost::Nothing,
            judge => Cost::Said(format!(
                "When a name changes, every stored answer is read again, and the judge reads each answer that has it \
                 for {}.",
                dollars(judge)
            )),
        }),
        Change::Brand => brand(judge(answer)?, body),
    }
}

/// What saving the brand costs. The server judges by a model unless the save says by names alone, whatever judged the
/// brand before, and a model that is picked also sorts the prompts.
fn brand(judge: u64, body: &Value) -> Option<Cost> {
    let given = |what: &str| body.get(what).and_then(Value::as_str);
    let by_names = given("judgeMode") == Some("names");
    let picks = given("judgePlugin").is_some();
    if by_names && !picks {
        return Some(Cost::Nothing);
    }
    // Judged by names until now, the server names no price for the model that reads from now on.
    let is_known = judge > 0 && !by_names;
    is_known.then(|| {
        Cost::Said(format!(
            "When a name or the judge changes, every stored answer is read again. The judge reads each answer for {}.",
            dollars(judge)
        ))
    })
}

/// What the engines that are on cost for every prompt that is on.
fn tracking(projection: &Value) -> Option<Cost> {
    let monthly = projection.get("monthlyMicros")?.as_u64()?;
    // Without a prompt nothing is asked yet; the general question says what follows.
    (monthly > 0).then(|| {
        Cost::Said(format!(
            "Each engine that is on asks every prompt that is on, every day from now on. {}",
            about(monthly / DAYS_A_MONTH)
        ))
    })
}

/// What one prompt costs a day on the engines that are on, each answer read by the judge.
fn a_prompt(engines: &Value) -> Option<u64> {
    let judge = judge(engines)?;
    let is = |engine: &Value, what: &str| engine.get(what).and_then(Value::as_bool) == Some(true);
    list(engines, "engines")
        .iter()
        .filter(|engine| is(engine, "enabled") && is(engine, "offered"))
        .try_fold(0_u64, |total, engine| {
            let number = |what: &str| engine.get(what).and_then(Value::as_u64);
            let price = number("slowMicros").or_else(|| number("fastMicros"))?;
            let answer = price.checked_add(judge)?;
            total.checked_add(answer.checked_mul(number("samplesPerDay")?)?)
        })
}

fn judge(engines: &Value) -> Option<u64> {
    engines.get("projection")?.get("judgeMicros")?.as_u64()
}

fn about(daily: u64) -> String {
    let monthly = daily.saturating_mul(DAYS_A_MONTH);
    format!(
        "About {} a day, about {} a month.",
        dollars(daily),
        dollars(monthly)
    )
}

/// Millionths of a US dollar as an amount, at least to the cent: `$0.042`.
pub(super) fn dollars(micros: u64) -> String {
    let (whole, part) = (micros / 1_000_000, micros % 1_000_000);
    let part = format!("{part:06}");
    let (cents, rest) = part.split_at(2);
    format!("${whole}.{cents}{}", rest.trim_end_matches('0'))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn engines(judge: u64) -> Value {
        json!({
            "engines": [
                { "enabled": true, "offered": true, "samplesPerDay": 3, "fastMicros": 12_000, "slowMicros": 6_000 },
                { "enabled": true, "offered": true, "samplesPerDay": 1, "fastMicros": 30_000, "slowMicros": null },
                { "enabled": false, "offered": true, "samplesPerDay": 1, "fastMicros": 90_000, "slowMicros": null },
                { "enabled": true, "offered": false, "samplesPerDay": 1, "fastMicros": 0, "slowMicros": null },
            ],
            "projection": { "judgeMicros": judge, "monthlyMicros": 45_000_000 },
        })
    }

    fn sentences(change: &Change, answer: &Value) -> String {
        match said(change, answer, &Value::Null) {
            Some(Cost::Said(sentence)) => sentence,
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn an_amount_has_cents_and_no_empty_digits() {
        assert_eq!(dollars(42_000), "$0.042");
        assert_eq!(dollars(1_500_000), "$1.50");
        assert_eq!(dollars(0), "$0.00");
        assert_eq!(dollars(12_345_678), "$12.345678");
    }

    #[test]
    fn a_prompt_costs_what_the_engines_that_are_on_take_for_it() {
        assert_eq!(a_prompt(&engines(1_000)), Some(3 * 7_000 + 31_000));
        let one = sentences(&Change::Prompts(1), &engines(1_000));
        assert_eq!(
            one,
            "Each engine that is on asks this prompt every day from now on. About $0.052 a day, about $1.56 a month."
        );
        let ten = sentences(&Change::Prompts(10), &engines(1_000));
        assert!(ten.contains("each of these 10 prompts"), "{ten}");
        assert!(
            ten.ends_with("About $0.52 a day, about $15.60 a month."),
            "{ten}"
        );
        let off = json!({ "engines": [], "projection": { "judgeMicros": 1_000 } });
        assert_eq!(
            said(&Change::Prompts(1), &off, &Value::Null),
            Some(Cost::Nothing)
        );
    }

    #[test]
    fn a_missing_price_is_not_nothing() {
        let mut unknown = engines(1_000);
        unknown["engines"][1]["fastMicros"] = Value::Null;
        assert_eq!(said(&Change::Prompts(1), &unknown, &Value::Null), None);
        let empty = json!({ "engines": [] });
        for change in [
            Change::Prompts(1),
            Change::Names,
            Change::Brand,
            Change::Resume,
            Change::Engines,
        ] {
            assert_eq!(said(&change, &empty, &Value::Null), None, "{change:?}");
        }
    }

    #[test]
    fn the_engines_cost_their_month_over_its_days() {
        let resumed = sentences(&Change::Resume, &engines(1_000));
        assert!(
            resumed.ends_with("About $1.50 a day, about $45.00 a month."),
            "{resumed}"
        );
        let chosen = json!({ "monthlyMicros": 0 });
        assert_eq!(said(&Change::Engines, &chosen, &Value::Null), None);
    }

    #[test]
    fn a_name_costs_only_where_a_model_judges() {
        let judged = sentences(&Change::Names, &engines(2_000));
        assert!(judged.ends_with("for $0.002."), "{judged}");
        let by_names = said(&Change::Names, &engines(0), &Value::Null);
        assert_eq!(by_names, Some(Cost::Nothing));
    }

    #[test]
    fn a_brand_is_judged_by_a_model_unless_it_is_saved_for_its_names() {
        let saved = |judge, body: Value| said(&Change::Brand, &engines(judge), &body);
        let by_names = json!({ "judgeMode": "names" });
        assert_eq!(saved(0, by_names.clone()), Some(Cost::Nothing));
        assert_eq!(saved(2_000, by_names), Some(Cost::Nothing));
        for body in [
            json!({ "name": "Example" }),
            json!({ "judgeMode": null }),
            json!({ "judgeMode": "model" }),
            json!({ "judgeMode": "names", "judgePlugin": "ever.model.fake" }),
        ] {
            assert_eq!(saved(0, body.clone()), None, "a model begins: {body}");
        }
        let again = sentences(&Change::Brand, &engines(2_000));
        assert_eq!(
            again,
            "When a name or the judge changes, every stored answer is read again. The judge reads each answer for $0.002."
        );
    }

    #[test]
    fn only_what_is_asked_more_is_a_change() {
        let changed = |name: &str, body: &Value| change(name, body);
        let lines = json!({ "lines": "one\n\n two \r\n" });
        assert_eq!(
            changed("pasteVisibilityPrompts", &lines),
            Some(Change::Prompts(2))
        );
        let on = json!({ "enabled": true });
        assert_eq!(
            changed("updateVisibilityPrompt", &on),
            Some(Change::Prompts(1))
        );
        for body in [json!({ "enabled": false }), json!({ "tags": ["a"] })] {
            assert_eq!(changed("updateVisibilityPrompt", &body), Some(Change::None));
        }
        assert_eq!(
            changed("saveMarkets", &Value::Null),
            None,
            "markets ask nothing by themselves"
        );
    }
}
