// SPDX-License-Identifier: Apache-2.0
//! The service `toolbox.jobs@1` and what its methods take.

use std::collections::BTreeSet;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError, Nothing};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::run::{JobRun, ToolRunId};

/// The longest key of a run, in characters.
pub const KEY_LENGTH: usize = 200;
/// How many runs one call of `read` asks for at most.
pub const MAX_READ: usize = 100;

const OUT_OF_RANGE: &str = "out_of_range";

/// The question what a job would cost.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AskPrice {
    /// The project it is for. What another project paid for lowers no price here.
    pub project: ProjectId,
    /// The job, such as `company.find`.
    pub job: String,
    /// The values, by the names of the job's input.
    pub input: Map<String, Value>,
}

/// The most a job can cost, before it starts.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct JobPrice {
    /// In US dollars. Nothing when a price is not known, which is never the same as free: a page says "The price is not
    /// known".
    pub most_usd: Option<f64>,
    /// Whether it is long work: `run` then answers with a run that is still working.
    pub waits: bool,
}

/// A job that starts now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StartRun {
    /// What the caller names this run, at most [`KEY_LENGTH`] characters. The same key is the same run of the workspace,
    /// for as long as the workspace stands. Nothing personal belongs in it, because it is never erased.
    pub key: String,
    /// The project it is for. The run is seen in no other one.
    pub project: ProjectId,
    /// The job, such as `company.find`.
    pub job: String,
    /// The values, by the names of the job's input.
    pub input: Map<String, Value>,
    /// The most the run may cost in all, in US dollars. A tool that costs more, or whose price is not known, is then left
    /// out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most_usd: Option<f64>,
    /// Fields of the job's output that the caller does not want, such as the author of a post: the names of one result,
    /// and in a list they go from every row. They are dropped before anything is kept, and what the service sent is then
    /// not kept either. A name the job does not have is refused like a wrong input.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub leave_out: BTreeSet<String>,
    /// Who starts it: the history names them, and the budget of a key counts it. Work that a key began says that key here,
    /// also when a job goes on with it later. [`Actor::Module`] passes by the budget of the key.
    pub actor: Actor,
    /// The record it is run for, such as a search. The history links to it.
    pub what_for: RecordRef,
}

impl StartRun {
    /// Refuses a key that is empty or too long, and a highest price that is no amount. Whoever implements
    /// [`ToolboxJobs`] asks this first.
    pub fn check(&self) -> Answer<()> {
        let length = self.key.chars().count();
        if !(1..=KEY_LENGTH).contains(&length) {
            let log = format!("a key needs 1 to {KEY_LENGTH} characters, and this has {length}");
            return Err(CallError::permanent(OUT_OF_RANGE, log));
        }
        let is_amount = |usd: f64| usd.is_finite() && usd >= 0.0;
        if !self.most_usd.is_none_or(is_amount) {
            let log = format!("a highest price of {:?} US dollars", self.most_usd);
            return Err(CallError::permanent(OUT_OF_RANGE, log));
        }
        Ok(())
    }

    /// Whether another start with the same key asks for the same: the project, the job, its input and what is left out.
    /// Who asks, what for and the highest price may differ, because a second try may come from somebody else. Of a run
    /// that was erased only the project and the job are left to compare.
    #[must_use]
    pub fn asks_the_same(&self, other: &Self) -> bool {
        self.project == other.project
            && self.job == other.job
            && self.input == other.input
            && self.leave_out == other.leave_out
    }
}

/// Runs to read. One that is of another project, or that a person started on the page, is not among the answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadRuns {
    /// The project they are for.
    pub project: ProjectId,
    /// By their ids.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<ToolRunId>,
    /// By the keys they were started with, for a caller that never saw the id. A key without a run started nothing, however
    /// long ago that was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
}

impl ReadRuns {
    /// Refuses more than [`MAX_READ`]. Whoever implements [`ToolboxJobs`] asks this first.
    pub fn check(&self) -> Answer<()> {
        let count = self.ids.len() + self.keys.len();
        if count <= MAX_READ {
            return Ok(());
        }
        let log = format!("{count} runs, and at most {MAX_READ} are read at once");
        Err(CallError::permanent(OUT_OF_RANGE, log))
    }
}

/// Whether tools may look for people in this workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PeopleSearch {
    /// Off until an owner turns it on.
    pub on: bool,
    /// What the owner said it is for.
    pub purpose: Option<String>,
}

contract! {
    /// The jobs a workspace can have done by outside tools.
    pub trait ToolboxJobs = "toolbox.jobs" @ 1, Service {
        /// The most a job can cost with this input, and whether it takes a while. Nothing is called and nothing is kept.
        ///
        /// It is refused as `run` is: an unknown job, people while people search is off, an input that is wrong, no tool.
        /// A budget refuses only `run`.
        fn price(AskPrice) -> Result<JobPrice, Problem> as "price", resend Safe;
        /// Has the job done, and answers with the run: ended, or still working. It answers after ten seconds at most, a
        /// second before the deadline of the call, and at once when a service says that its work goes on. The end is told
        /// by [`RunFinished`](crate::RunFinished). A module that was switched off meanwhile never hears of it, and reads
        /// its keys when it is back. When a tool finds nothing or a service fails, the next tool of the job is asked,
        /// within the highest price.
        ///
        /// Whether whoever starts it may spend money is asked by the caller, before it calls. In the demo it is refused
        /// with `DEMO_UNAVAILABLE`, while [`price`](Self::price) answers.
        ///
        /// A key that was used gives the first run again, in the state it has by now, before anything can be refused. So a
        /// caller that got no answer asks once more. A start that was refused leaves its key free. After a lost answer of
        /// a service ([`RunFailure::outcome_known`](crate::RunFailure::outcome_known)) no other tool is asked, unless the
        /// call was free for certain and only read. Only a new key, which a person wants, tries again. That holds after the
        /// run was erased too: its key gives it back as [`RunState::Erased`](crate::RunState::Erased), and nobody is
        /// called.
        fn run(StartRun) -> Result<JobRun, Problem> as "run", resend Safe;
        /// What came of runs of a project, in the order they started. One that nobody started is not among them; one that
        /// was erased is, without its result.
        fn read(ReadRuns) -> Vec<JobRun> as "read", resend Safe;
        /// Whether tools may look for people here, and what for.
        fn people_search(Nothing) -> PeopleSearch as "people-search", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;
    use crate::testing::start_of;

    #[test]
    fn every_method_may_be_asked_again() {
        let operations = <dyn ToolboxJobs as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = ["price", "run", "read", "people-search"];
        assert_eq!(marks, expected.map(|name| (name, Resend::Safe, false)));
        let name = <dyn ToolboxJobs as Contract>::CONTRACT.to_string();
        assert_eq!(name, "toolbox.jobs@1");
    }

    #[test]
    fn a_start_has_a_key_and_an_amount_for_its_highest_price() {
        let good = start_of("company.find", 1);
        assert_eq!(good.check(), Ok(()));
        let edge = StartRun {
            key: "é".repeat(KEY_LENGTH),
            most_usd: Some(0.0),
            ..good.clone()
        };
        assert_eq!(edge.check(), Ok(()));
        let long = "é".repeat(KEY_LENGTH + 1);
        for key in [String::new(), long] {
            let start = StartRun {
                key,
                ..good.clone()
            };
            assert_eq!(start.check().expect_err("a mistake").code, "out_of_range");
        }
        for most in [-0.01, f64::NAN, f64::INFINITY] {
            let start = StartRun {
                most_usd: Some(most),
                ..good.clone()
            };
            assert_eq!(start.check().expect_err("a mistake").code, "out_of_range");
        }
    }

    #[test]
    fn a_start_that_leaves_nothing_out_is_written_as_before() {
        let start = start_of("company.find", 1);
        let written = serde_json::to_value(&start).expect("a value");
        assert_eq!(written.get("leave_out"), None);
        let read: StartRun = serde_json::from_value(written).expect("a start");
        assert_eq!(read, start);
        let cut = StartRun {
            leave_out: BTreeSet::from(["site".to_owned()]),
            ..start.clone()
        };
        assert!(!cut.asks_the_same(&start), "another answer is wanted");
    }

    #[test]
    fn at_most_a_hundred_runs_are_read_at_once() {
        let start = start_of("company.find", 1);
        let mut ask = ReadRuns {
            project: start.project,
            ids: Vec::new(),
            keys: vec![start.key; MAX_READ],
        };
        assert_eq!(ask.check(), Ok(()));
        ask.ids.push(ToolRunId(start.what_for.id));
        assert_eq!(ask.check().expect_err("a mistake").code, "out_of_range");
    }
}
