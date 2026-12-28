// SPDX-License-Identifier: Apache-2.0

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Fields, Named};

/// Several jobs joined for one result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recipe {
    /// Always `recipe`.
    pub kind: String,
    /// The version of the format.
    pub version: u32,
    /// Its name.
    pub id: String,
    /// What people call it.
    pub title: String,
    /// What it gives.
    pub about: String,
    /// Other words people ask for it with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    /// What it takes.
    pub input: Fields,
    /// What happens, in this order.
    pub steps: Vec<Step>,
    /// How the results of the steps become one list.
    pub result: RecipeResult,
    /// How often it is worth running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    /// The same work described for an agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
}

/// One step of a recipe: a job or one tool, run once or for every entry of a list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Step {
    /// Its name, under which later steps find its result.
    pub id: String,
    /// What people call it.
    pub title: String,
    /// The job it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
    /// The tool it runs, when only one will do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The list it runs over, once for every entry, which the step knows as `item`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub each: Option<String>,
    /// The most entries it runs for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most: Option<u32>,
    /// What it gives the job.
    pub with: Named<Value>,
    /// The step is left out when this does not hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// Whether the recipe goes on when the step fails.
    #[serde(default)]
    pub optional: bool,
}

/// The one list a recipe gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecipeResult {
    /// Where the rows are.
    pub rows: String,
    /// What makes a row the same one the next time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub key: Vec<String>,
    /// Answers of other steps to put beside a row, under these names.
    #[serde(default, skip_serializing_if = "Named::is_empty")]
    pub join: Named<String>,
}

/// How often a recipe is worth running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Schedule {
    /// What the form offers first.
    pub suggest: Rhythm,
}

/// How often something happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Rhythm {
    /// Every day.
    Daily,
    /// Every week.
    Weekly,
    /// Every month.
    Monthly,
}
