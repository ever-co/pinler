// SPDX-License-Identifier: Apache-2.0
//! The cases of the old comparison, one by one, and the edges the plan names.

use ever_pinler_research_api::{Observed, RankEvidence, RankFinding, RunId};
use serde_json::{Value, json};
use time::macros::datetime;
use uuid::Uuid;

use super::*;

const EARLIER: &str = "2026-08-03T12:00:00Z";
const LATER: &str = "2026-08-04T12:00:00.250+02:00";

fn finding(place: Value, observed_at: &str) -> RankFinding {
    let number = serde_json::from_value(place).ok();
    RankFinding {
        position: 0,
        value: number.map(Observed::Number),
        market: Some(Value::from("google.com")),
        country: Some(Value::from("US")),
        language: Some(Value::from("en")),
        device: Some(Value::from("desktop")),
        observed_at: Some(Value::from(observed_at)),
        search_id: None,
    }
}

fn evidence(finding: RankFinding) -> RankEvidence {
    RankEvidence {
        run: RunId(Uuid::nil()),
        ranks: 1,
        single: Some(finding),
    }
}

fn at(place: Value, observed_at: &str) -> Option<Position> {
    position(&evidence(finding(place, observed_at)))
}

fn change(earlier: RankFinding, now: RankFinding) -> Option<Moved> {
    let (earlier, now) = (position(&evidence(earlier)), position(&evidence(now)));
    moved(earlier.as_ref(), now.as_ref())
}

#[test]
fn a_check_that_moves_from_3_to_7_keeps_both_places_and_the_newer_time() {
    let found = change(finding(json!(3), EARLIER), finding(json!(7), LATER));
    let expected = Moved {
        previous: 3,
        current: 7,
        at: datetime!(2026-08-04 12:00:00.250 +02:00),
    };
    assert_eq!(found, Some(expected));
}

#[test]
fn the_same_place_is_no_change() {
    assert_eq!(
        change(finding(json!(3), EARLIER), finding(json!(3), LATER)),
        None
    );
}

#[test]
fn another_market_country_language_or_device_is_no_change() {
    let set = |member: &str, value: Option<Value>| {
        let mut now = finding(json!(7), LATER);
        match member {
            "market" => now.market = value,
            "country" => now.country = value,
            "language" => now.language = value,
            _ => now.device = value,
        }
        change(finding(json!(3), EARLIER), now)
    };
    for member in ["market", "country", "language", "device"] {
        assert_eq!(set(member, Some(Value::from("other"))), None, "{member}");
    }
    assert_eq!(set("country", None), None, "a country on one side only");
}

#[test]
fn a_missing_country_on_both_sides_is_the_same_country() {
    let without = |place: Value, observed_at: &str| RankFinding {
        country: None,
        ..finding(place, observed_at)
    };
    let found = change(without(json!(3), EARLIER), without(json!(7), LATER));
    assert_eq!(found.map(|moved| moved.current), Some(7));
}

#[test]
fn only_one_rank_finding_counts() {
    let mut two = evidence(finding(json!(3), EARLIER));
    two.ranks = 2;
    assert_eq!(position(&two), None);
    let none = RankEvidence {
        run: RunId(Uuid::nil()),
        ranks: 0,
        single: None,
    };
    assert_eq!(position(&none), None);
}

#[test]
fn a_place_is_a_whole_number_from_1_to_2147483647() {
    assert!(at(json!(1), EARLIER).is_some());
    assert!(at(json!(2_147_483_647), EARLIER).is_some());
    assert!(at(json!(3.0), EARLIER).is_some(), "a whole fraction");
    for refused in [json!(0), json!(-3), json!(2_147_483_648_u64), json!(3.5)] {
        assert_eq!(at(refused.clone(), EARLIER), None, "{refused}");
    }
    let text = RankFinding {
        value: Some(Observed::Text("3".to_owned())),
        ..finding(json!(3), EARLIER)
    };
    assert_eq!(position(&evidence(text)), None, "a number written as text");
}

#[test]
fn market_language_and_device_are_more_than_spaces() {
    let blank = RankFinding {
        market: Some(Value::from(" \t")),
        ..finding(json!(3), EARLIER)
    };
    assert_eq!(position(&evidence(blank)), None);
    let number = RankFinding {
        device: Some(json!(1)),
        ..finding(json!(3), EARLIER)
    };
    assert_eq!(position(&evidence(number)), None);
}

#[test]
fn the_time_needs_a_zone() {
    for refused in [
        "2026-08-03T12:00:00",
        "2026-08-03 12:00:00Z",
        "2026-08-03",
        "yesterday",
    ] {
        assert_eq!(at(json!(3), refused), None, "{refused}");
    }
    assert!(at(json!(3), "2026-08-03T12:00:00.123456-05:30").is_some());
    let missing = RankFinding {
        observed_at: None,
        ..finding(json!(3), EARLIER)
    };
    assert_eq!(position(&evidence(missing)), None);
}

#[test]
fn the_newer_place_must_be_observed_later_to_the_millisecond() {
    assert_eq!(
        change(finding(json!(3), LATER), finding(json!(7), LATER)),
        None,
        "equal"
    );
    assert_eq!(
        change(finding(json!(3), LATER), finding(json!(7), EARLIER)),
        None,
        "earlier"
    );
    let first = finding(json!(3), "2026-08-03T12:00:00.1231Z");
    let second = finding(json!(7), "2026-08-03T12:00:00.1239Z");
    assert_eq!(change(first, second), None, "the same millisecond");
}

#[test]
fn the_same_search_of_the_supplier_is_no_change_and_a_missing_one_is_no_reason() {
    let with = |place: Value, observed_at: &str, search: Option<Value>| RankFinding {
        search_id: search,
        ..finding(place, observed_at)
    };
    let same = Some(Value::from("serp-1"));
    let found = change(
        with(json!(3), EARLIER, same.clone()),
        with(json!(7), LATER, same),
    );
    assert_eq!(found, None);
    let missing = change(with(json!(3), EARLIER, None), with(json!(7), LATER, None));
    assert!(missing.is_some(), "no id on either side");
    let empty = Some(Value::from(""));
    let found = change(
        with(json!(3), EARLIER, empty.clone()),
        with(json!(7), LATER, empty),
    );
    assert!(found.is_some(), "an empty id is no id");
    let other = change(
        with(json!(3), EARLIER, Some(Value::from("serp-1"))),
        with(json!(7), LATER, Some(Value::from("serp-2"))),
    );
    assert!(other.is_some());
}

#[test]
fn an_earlier_run_without_a_position_gives_no_alert() {
    let now = at(json!(7), LATER);
    assert_eq!(moved(None, now.as_ref()), None);
    let earlier = at(json!(3), EARLIER);
    assert_eq!(moved(earlier.as_ref(), None), None);
}

/// The finding of a stored observation, as `research` hands it over.
fn finding_of(position: usize, observation: &Value) -> RankFinding {
    let details = observation
        .get("details")
        .filter(|details| details.is_object());
    let member = |name: &str| details.and_then(|details| details.get(name)).cloned();
    let value = observation.get("value").cloned().unwrap_or(Value::Null);
    RankFinding {
        position: u32::try_from(position).unwrap_or(u32::MAX),
        value: serde_json::from_value(value).unwrap_or(None),
        market: member("market"),
        country: member("country"),
        language: member("language"),
        device: member("device"),
        observed_at: member("observedAt"),
        search_id: member("supplierSearchId"),
    }
}

/// What the old code kept of a position: the place, the time, the id of the search and the context as one text.
fn as_the_old_code_kept_it((stored,): (String,)) -> Value {
    let observations: Vec<Value> = serde_json::from_str(&stored).unwrap_or_default();
    let ranks: Vec<(usize, &Value)> = observations
        .iter()
        .enumerate()
        .filter(|(_, one)| one.get("kind") == Some(&Value::from("rank")))
        .collect();
    let single = match ranks.as_slice() {
        [(position, observation)] => Some(finding_of(*position, observation)),
        _ => None,
    };
    let evidence = RankEvidence {
        run: RunId(Uuid::nil()),
        ranks: u64::try_from(ranks.len()).unwrap_or(u64::MAX),
        single,
    };
    let Some(found) = position(&evidence) else {
        return Value::Null;
    };
    let context = json!([found.market, found.country, found.language, found.device]);
    json!({
        "value": found.place,
        "date": ever_pinler_core::moment::text(found.at).unwrap_or_default(),
        "supplierSearchId": found.search.unwrap_or(Value::Null),
        "context": context.to_string(),
    })
}

#[test]
fn the_position_of_a_run_is_read_as_the_old_worker_read_it() {
    let checked = ever_pinler_golden_cases::check(
        ever_pinler_golden_cases::cases!("alerts/rank-position"),
        as_the_old_code_kept_it,
    );
    assert!(checked.is_ok(), "{checked:?}");
}
