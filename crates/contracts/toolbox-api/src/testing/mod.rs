// SPDX-License-Identifier: Apache-2.0
//! For tests: a toolbox whose jobs stand in a file, made-up starts, and the suite that fake and module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;

use std::collections::BTreeSet;

use ever_pinler_catalog_api::Job;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::PersonId;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::CountedIds;
use serde::Deserialize;
use serde_json::{Map, Value, json};

pub use fake::FakeToolbox;

use crate::StartRun;

/// The made-up jobs of this crate. Their names are those of the catalog, their tools and answers are not.
const JOBS: &str = include_str!("jobs.json");

/// A job as the catalog describes it, with the one tool that does it here.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MadeUpJob {
    /// The job.
    pub job: Job,
    /// Its tool. Without one nobody connected a service that does it.
    #[serde(default)]
    pub tool: Option<MadeUpTool>,
}

/// A tool that answers what the file says, whatever it is asked.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MadeUpTool {
    /// Its name.
    pub id: String,
    /// What people call its service.
    pub service: String,
    /// The site of the service.
    pub host: String,
    /// The most one call costs in US dollars, when that is known.
    #[serde(default)]
    pub most_usd: Option<f64>,
    /// Whether it is long work.
    #[serde(default)]
    pub waits: bool,
    /// What it answers.
    pub answer: MadeUpAnswer,
}

/// What a made-up tool answers.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum MadeUpAnswer {
    /// This result.
    Found {
        /// One result, or a list.
        result: Value,
        /// What the service says it cost.
        #[serde(default)]
        cost_usd: Option<f64>,
    },
    /// Nothing, for no money.
    Nothing,
    /// It refuses, and it is known that nothing was done.
    Failed {
        /// The code.
        code: String,
        /// What a person reads.
        message: String,
    },
    /// No answer comes, and nobody knows whether the work was done.
    Lost,
}

/// Reads jobs from a text in the form of `jobs.json` of this module.
pub fn read_jobs(text: &str) -> serde_json::Result<Vec<MadeUpJob>> {
    serde_json::from_str(text)
}

/// The jobs the suite uses.
#[must_use]
pub fn jobs() -> Vec<MadeUpJob> {
    read_jobs(JOBS).expect("the file of this crate")
}

/// An input that a job of [`jobs`] takes.
#[must_use]
pub fn input_of(job: &str) -> Map<String, Value> {
    let input = match job {
        "company.find" | "code.find" => json!({ "words": "small hotels" }),
        "company.similar" | "people.find" => json!({ "site": "birch-hotels.example" }),
        "email.find" => json!({ "name": "Anna Example", "site": "birch-hotels.example" }),
        "site.technology.users" => json!({ "product": "a booking form" }),
        _ => json!({ "url": "https://birch-hotels.example/" }),
    };
    input.as_object().cloned().unwrap_or_default()
}

/// A start of a job of [`jobs`] with a key of this number, by a person, for a made-up search in a made-up project.
#[must_use]
pub fn start_of(job: &str, count: u64) -> StartRun {
    let people = ModuleId::from_static("people");
    let search = RecordKind::from_static("search");
    StartRun {
        key: format!("people:search:{count}"),
        project: ProjectId(CountedIds::nth(0x9A0_0000)),
        job: job.to_owned(),
        input: input_of(job),
        most_usd: None,
        leave_out: BTreeSet::new(),
        actor: Actor::Person(PersonId(CountedIds::nth(1))),
        what_for: RecordRef::new(people, search, CountedIds::nth(0x5EA_0000 + count)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_input_fits_its_job() {
        for made_up in jobs() {
            let input = input_of(&made_up.job.id);
            let problems = made_up.job.input.problems(&input);
            assert_eq!(problems, [], "{}", made_up.job.id);
        }
    }
}
