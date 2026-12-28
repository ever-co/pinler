// SPDX-License-Identifier: Apache-2.0

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Effect, Fields};

/// A file of `jobs/`: an area and what people want done in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JobsFile {
    /// Always `jobs`.
    pub kind: String,
    /// The version of the format.
    pub version: u32,
    /// The name of the area, which is also the name of the file.
    pub area: String,
    /// What people call the area.
    pub title: String,
    /// What belongs to it.
    pub about: String,
    /// The jobs of the area.
    pub jobs: Vec<Job>,
}

/// A field of work, such as finding people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    /// Its name.
    pub id: String,
    /// What people call it.
    pub title: String,
    /// What belongs to it.
    pub about: String,
}

/// Something people want done, whichever service does it. Every tool that does it takes and gives the same.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Job {
    /// Its name: the thing and what happens to it, for example `email.find` or `company.funding.new`.
    pub id: String,
    /// What people call it.
    pub title: String,
    /// What it does.
    pub about: String,
    /// Other words people ask for it with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    /// Real questions in normal words that it answers, which the search has to find it by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asks: Vec<String>,
    /// What it does to the outside world.
    pub effect: Effect,
    /// Whether its results are about persons.
    #[serde(default)]
    pub personal: bool,
    /// Whether it gives one result or a list.
    pub gives: Gives,
    /// What it takes.
    pub input: Fields,
    /// One result.
    pub output: Fields,
    /// Its area. A file of `jobs/` says it once for all.
    #[serde(default)]
    pub area: String,
}

/// How many results a job gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Gives {
    /// One result or none.
    One,
    /// Any number of them.
    List,
}
