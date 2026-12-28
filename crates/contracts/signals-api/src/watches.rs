// SPDX-License-Identifier: Apache-2.0
//! The service `signals.watches@1`.

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;

use crate::figure::{AskFigures, ThingFigures};
use crate::kind::KindHere;
use crate::price::WatchPrice;
use crate::signal::{AskAtCompanies, AskFound, AtCompany, FoundSignal};
use crate::watch::{NewWatch, StartWatch, StopWatch, Watch};

/// The longest key of a start, in characters.
pub const KEY_LENGTH: usize = 200;

impl StartWatch {
    /// Refuses a key that is empty or too long. Whoever implements [`Watches`] asks this first.
    pub fn check(&self) -> Answer<()> {
        let length = self.key.chars().count();
        if (1..=KEY_LENGTH).contains(&length) {
            return Ok(());
        }
        let log = format!("a key needs 1 to {KEY_LENGTH} characters, and this has {length}");
        Err(CallError::permanent("out_of_range", log))
    }

    /// Whether another start with the same key asks for the same watch. Who asks and which price they read may differ,
    /// because a second try can come from somebody else.
    #[must_use]
    pub fn asks_the_same(&self, other: &Self) -> bool {
        self.watch == other.watch
    }
}

contract! {
    /// What a project watches, and what was found.
    pub trait Watches = "signals.watches" @ 1, Service {
        /// The kinds this version has, each with what is missing before it works in this project.
        fn kinds(ProjectId) -> Vec<KindHere> as "kinds", resend Safe;
        /// What a watch would cost. Nothing is kept and nothing is paid. It is refused as `watch` is, but for the limit of
        /// the project and for one that is there already.
        fn price(NewWatch) -> Result<WatchPrice, Problem> as "price", resend Safe;
        /// Starts a watch. Its first look follows soon and makes no signal: what is there now is no news.
        ///
        /// It asks others whether the thing is there, so it is not a part of the transaction of the caller. A key that was
        /// used gives the first watch again, in the state it has by now, before anything can be refused. A start that was
        /// refused leaves its key free. The same key with another watch is a mistake, `key_in_use`.
        fn watch(StartWatch) -> Result<Watch, Problem> as "watch", resend Safe;
        /// Ends a watch. What it found stays. One that ended before is fine.
        fn stop(StopWatch) -> Result<Watch, Problem> as "stop", resend Safe;
        /// What was found, the newest first by the time it was found. What somebody threw out is not among it.
        fn found(AskFound) -> Vec<FoundSignal> as "found", resend Safe;
        /// Which of these companies had a signal of a kind, in the order they were asked for. A company nobody watches for
        /// it is no "no".
        fn at_companies(AskAtCompanies) -> Vec<AtCompany> as "at-companies", resend Safe;
        /// The figures of a watch, or [`watch_not_found`](crate::watch_not_found). A day that was not read is a gap.
        fn figures(AskFigures) -> Result<Vec<ThingFigures>, Problem> as "figures", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;
    use crate::testing::start_of;

    #[test]
    fn every_method_may_be_asked_again() {
        let operations = <dyn Watches as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            "kinds",
            "price",
            "watch",
            "stop",
            "found",
            "at-companies",
            "figures",
        ];
        assert_eq!(marks, expected.map(|name| (name, Resend::Safe, false)));
        let name = <dyn Watches as Contract>::CONTRACT.to_string();
        assert_eq!(name, "signals.watches@1");
    }

    #[test]
    fn a_start_has_a_key() {
        let good = start_of("https://forno.example/prices", 1);
        assert_eq!(good.check(), Ok(()));
        for key in [String::new(), "é".repeat(KEY_LENGTH + 1)] {
            let start = StartWatch {
                key,
                ..good.clone()
            };
            assert_eq!(start.check().expect_err("a mistake").code, "out_of_range");
        }
    }
}
