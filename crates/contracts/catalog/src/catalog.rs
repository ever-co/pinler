// SPDX-License-Identifier: Apache-2.0

use std::borrow::Cow;
use std::collections::BTreeMap;

use ever_pinler_agents_api::AssistantPack;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Area, Destination, Example, Job, Provider, Recipe, Tool};

/// Everything the files say, under the names they have.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalog {
    /// The version of the packed bundle it came from.
    pub version: Option<String>,
    /// The areas.
    pub areas: BTreeMap<String, Area>,
    /// What people want done.
    pub jobs: BTreeMap<String, Job>,
    /// The services.
    pub providers: BTreeMap<String, Provider>,
    /// What they can do.
    pub tools: BTreeMap<String, Tool>,
    /// The examples, under their paths.
    pub examples: BTreeMap<String, Example>,
    /// Several jobs for one result.
    pub recipes: BTreeMap<String, Recipe>,
    /// Where a product can be listed.
    pub destinations: BTreeMap<String, Destination>,
    /// Instructions for agents that belong to no recipe.
    pub skills: BTreeMap<String, Skill>,
    /// Ready assistants. Each is a proposal, and a person says yes to its plan.
    pub assistant_packs: BTreeMap<String, AssistantPack>,
}

/// Instructions for an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    /// Its name.
    pub id: String,
    /// What it says.
    pub text: String,
}

impl Catalog {
    /// The service a tool belongs to.
    #[must_use]
    pub fn provider_of(&self, tool: &Tool) -> Option<&Provider> {
        self.providers.get(tool.provider())
    }

    /// The job a tool does: one of the catalog, or the one it describes itself.
    #[must_use]
    pub fn job_of(&self, tool: &Tool) -> Option<Cow<'_, Job>> {
        match &tool.does {
            Some(does) => self.jobs.get(does).map(Cow::Borrowed),
            None => tool.own_job().map(Cow::Owned),
        }
    }

    /// The tools that do a job, by name.
    pub fn tools_for<'a>(&'a self, job: &'a str) -> impl Iterator<Item = &'a Tool> {
        let does = move |tool: &&Tool| tool.does.as_deref() == Some(job);
        self.tools.values().filter(does)
    }
}
