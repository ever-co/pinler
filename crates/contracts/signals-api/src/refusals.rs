// SPDX-License-Identifier: Apache-2.0
//! What a person reads when a watch does not start. The page, the API and the command line say the same.

use ever_pinler_core::contract::CallError;
use ever_pinler_core::problem::{FieldProblem, MissingSetup, Problem};

use crate::kind::SignalKind;
use crate::watch::{MAX_SITES, WatchId};

/// How many watches a project has at most.
const MAX_WATCHES: usize = 50;

/// No such watch in this project.
#[must_use]
pub fn watch_not_found() -> Problem {
    Problem::not_found("Watch was not found.")
}

/// Members of a watch break their rules, each with a sentence of its own.
#[must_use]
pub fn check_watch(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the watch.", errors)
}

/// The kind cannot be looked for at this thing, such as job ads on a page, or this version does not have it.
#[must_use]
pub fn kind_does_not_fit(kind: &SignalKind) -> Problem {
    check_watch(vec![FieldProblem {
        path: "kinds".to_owned(),
        message: format!("{kind} cannot be looked for here"),
    }])
}

/// The key was used for another watch before. It is a mistake of the caller, so no person reads it.
#[must_use]
pub fn key_in_use(key: &str) -> CallError {
    CallError::permanent("key_in_use", format!("the key {key} had another watch"))
}

/// Nothing is at this address, or under this name. A watch on it would be silent for ever.
#[must_use]
pub fn nothing_there(address: &str) -> Problem {
    let mut problem = Problem::bad_request(format!("Nothing was found at {address}."));
    problem.code = "not_found".into();
    problem
}

/// The same thing is watched for the same kinds. The answer names the watch.
#[must_use]
pub fn watch_exists(watch: WatchId) -> Problem {
    Problem::conflict("watch_exists", "You already watch this.").with("watch", watch.to_string())
}

/// More companies than a watch looks at.
#[must_use]
pub fn too_many_companies(count: usize) -> Problem {
    let (most, count) = (thousands(MAX_SITES), thousands(count));
    let sentence = format!(
        "A watch has at most {most} companies. This one has {count}. Choose a smaller one."
    );
    Problem::conflict("limit_reached", sentence)
}

/// More watches than a project has.
#[must_use]
pub fn too_many_watches() -> Problem {
    let sentence =
        format!("A project has at most {MAX_WATCHES} watches. Stop one to start another.");
    Problem::conflict("limit_reached", sentence)
}

/// It would cost more than the limit of the project.
#[must_use]
pub fn over_limit(a_month_micros: u64, limit_micros: u64) -> Problem {
    let (cost, limit) = (dollars(a_month_micros), dollars(limit_micros));
    let sentence = format!(
        "This would cost about {cost} a month. The limit is {limit}. Look less often, watch fewer, or change the limit."
    );
    Problem::conflict("over_limit", sentence)
}

/// The price went up since the person read it, so nothing started.
#[must_use]
pub fn price_changed(a_month_micros: u64) -> Problem {
    let cost = dollars(a_month_micros);
    let sentence = format!("This costs about {cost} a month by now. Read the price again.");
    Problem::conflict("price_changed", sentence)
}

/// No tool can read this kind here. `kind` is what people call it, such as "Money and owners".
#[must_use]
pub fn not_set_up(kind: &str) -> Problem {
    let sentence = format!(
        "{kind} needs a service. Add one under Connections, or watch something that is free."
    );
    let setup = MissingSetup {
        missing: "service".to_owned(),
        add_at: "/connections".to_owned(),
        works_without: "Everything that is free is watched without a service.".to_owned(),
    };
    Problem::not_set_up(sentence, &setup)
}

/// Millionths of a US dollar as people write them, rounded up to a cent, so that nobody pays more than they read.
fn dollars(micros: u64) -> String {
    let cents = micros.div_ceil(10_000);
    format!("${}.{:02}", cents / 100, cents % 100)
}

/// A number with a comma between thousands.
fn thousands(count: usize) -> String {
    let digits = count.to_string();
    let mut written = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            written.push(',');
        }
        written.push(digit);
    }
    written
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[test]
    fn every_refusal_has_its_code_and_its_status() {
        let refusals = [
            (watch_not_found(), 404, "not_found"),
            (check_watch(Vec::new()), 400, "validation_failed"),
            (
                kind_does_not_fit(&SignalKind::JOB_ADS),
                400,
                "validation_failed",
            ),
            (nothing_there("bakery.example"), 400, "not_found"),
            (watch_exists(WatchId(Uuid::nil())), 409, "watch_exists"),
            (too_many_companies(1_204), 409, "limit_reached"),
            (too_many_watches(), 409, "limit_reached"),
            (over_limit(22_000_000, 5_000_000), 409, "over_limit"),
            (price_changed(560_001), 409, "price_changed"),
            (not_set_up("Money and owners"), 409, "not_set_up"),
        ];
        for (problem, status, code) in &refusals {
            assert_eq!((problem.status, &*problem.code), (*status, *code));
        }
        let sentence = |at: usize| refusals[at].0.message.as_str();
        assert_eq!(sentence(3), "Nothing was found at bakery.example.");
        let over = "This would cost about $22.00 a month. The limit is $5.00. Look less often, watch fewer, or change the limit.";
        assert_eq!(sentence(7), over);
        let changed = "This costs about $0.57 a month by now. Read the price again.";
        assert_eq!(sentence(8), changed);
        let misfit = &refusals[2].0.errors[0].message;
        assert_eq!(misfit, "job-ads cannot be looked for here");
        assert_eq!(key_in_use("a").code, "key_in_use");
    }

    #[test]
    fn a_price_is_never_rounded_down() {
        for (micros, written) in [
            (0, "$0.00"),
            (1, "$0.01"),
            (10_000, "$0.01"),
            (10_001, "$0.02"),
            (1_234_560_000, "$1234.56"),
        ] {
            assert_eq!(dollars(micros), written);
        }
        let written = [7, 500, 1_204, 1_000_000].map(thousands);
        assert_eq!(written, ["7", "500", "1,204", "1,000,000"]);
    }
}
