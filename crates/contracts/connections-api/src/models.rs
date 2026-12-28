// SPDX-License-Identifier: Apache-2.0
//! Which model does which kind of work: what an owner chose, and what is asked when nobody did.
//!
//! Every part that asks a model asks here first, with its kind of work. The rules stand in [`Choices::choose`], without a
//! database and without a clock, so the module, the fake and a page all give the same answer.

use std::collections::BTreeMap;

use ever_pinler_core::contract;
use ever_pinler_core::name::PartId;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// What a person reads when the workspace connected no model.
pub const NO_MODEL: &str =
    "Connect a model first: an owner connects one in the settings of the workspace.";

/// A kind of work that a model does.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Work {
    /// Ever SI: the chat.
    Chat,
    /// What an assistant thinks between its steps.
    Assistants,
    /// Texts, drafts, articles.
    Writing,
    /// Sorting and short answers, such as a label.
    Sorting,
}

impl Work {
    /// Every kind, in the order a page shows them.
    pub const ALL: [Self; 4] = [Self::Chat, Self::Assistants, Self::Writing, Self::Sorting];

    /// How a person calls it.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Chat => "Ever SI",
            Self::Assistants => "Assistants",
            Self::Writing => "Writing",
            Self::Sorting => "Sorting and short answers",
        }
    }
}

/// One model of one plugin.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ModelName {
    /// The plugin that asks the service.
    pub plugin: PartId,
    /// What the service calls the model, or none for the one the plugin takes by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

impl ModelName {
    /// The model a plugin takes by itself.
    #[must_use]
    pub const fn of(plugin: PartId) -> Self {
        Self {
            plugin,
            model: None,
        }
    }

    /// The model with this name at the service.
    #[must_use]
    pub fn named(plugin: PartId, model: impl Into<String>) -> Self {
        Self {
            plugin,
            model: Some(model.into()),
        }
    }
}

/// What a million units of text cost, in millionths of a US dollar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ModelPrice {
    /// Of the text that goes in.
    pub input: u64,
    /// Of the text that comes out.
    pub output: u64,
    /// The day an owner wrote it down. None for a model on this computer, which costs nothing.
    #[serde(default, with = "day::option", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub written_on: Option<Date>,
}

impl ModelPrice {
    const NOTHING: Self = Self {
        input: 0,
        output: 0,
        written_on: None,
    };

    /// Whether the model costs nothing.
    #[must_use]
    pub const fn is_nothing(self) -> bool {
        self.input == 0 && self.output == 0
    }
}

/// A part has a question for a model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ModelAsk {
    /// The kind of work it is.
    pub work: Work,
    /// The project it is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectId>,
    /// The model that a person, a pack or a file names for this one question. It goes before every choice, and is refused
    /// when it is not on the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named: Option<ModelName>,
    /// The model this part asks when nobody chose one. Without it that is the first one the workspace connected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usual: Option<ModelName>,
}

impl ModelAsk {
    /// A question of this kind of work, for no project.
    #[must_use]
    pub const fn new(work: Work) -> Self {
        Self {
            work,
            project: None,
            named: None,
            usual: None,
        }
    }

    /// For this project.
    #[must_use]
    pub const fn project(mut self, project: ProjectId) -> Self {
        self.project = Some(project);
        self
    }

    /// With the model somebody names for this question.
    #[must_use]
    pub fn named(mut self, model: ModelName) -> Self {
        self.named = Some(model);
        self
    }

    /// With the model this part asks by itself.
    #[must_use]
    pub fn usual(mut self, model: ModelName) -> Self {
        self.usual = Some(model);
        self
    }
}

/// Who chose a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChosenBy {
    /// Whoever asked named it.
    Question,
    /// An owner, for this project.
    Project,
    /// An owner, for the workspace.
    Workspace,
    /// Nobody: the part always asks this one.
    Usual,
    /// Nobody: it is the first one the workspace connected.
    First,
}

/// A model that may be asked, with what it costs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChosenModel {
    /// Which one.
    pub name: ModelName,
    /// What it costs. None when nobody said: that is not the same as nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<ModelPrice>,
}

/// The model for a question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ModelAnswer {
    /// The one to ask. It can have lost its account since it was chosen: then the plugin says so.
    pub first: ChosenModel,
    /// The one to ask when the first does not answer, only when an owner chose one: the text goes to another place then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<ChosenModel>,
    /// Who chose the first.
    pub chosen_by: ChosenBy,
}

contract! {
    /// The models of the workspace a call is for.
    pub trait Models = "connections.models" @ 1, Service {
        /// The model for a question, or why there is none: [`no_model`], [`not_allowed`], [`costs_money`] or
        /// [`price_unknown`]. It asks no model.
        fn choose(ModelAsk) -> Result<ModelAnswer, Problem> as "choose", resend Safe;
    }
}

/// The refusal when no model is connected.
#[must_use]
pub fn no_model() -> Problem {
    Problem::conflict("no_model", NO_MODEL)
}

/// The refusal of a model that is not on the list of the owners.
#[must_use]
pub fn not_allowed(model: &str) -> Problem {
    let sentence = format!(
        "{model} is not on the list of models this workspace may use. An owner can add it in the settings, under Models."
    );
    Problem::forbidden("model_not_allowed", sentence)
}

/// The refusal of a model with a price, where only models that cost nothing are used.
#[must_use]
pub fn costs_money(model: &str) -> Problem {
    let sentence =
        format!("This workspace only uses models that cost nothing, and {model} costs money.");
    Problem::forbidden("model_costs_money", sentence)
}

/// The refusal of a model nobody knows the price of, where only models that cost nothing are used.
#[must_use]
pub fn price_unknown(model: &str) -> Problem {
    let sentence = format!(
        "This workspace only uses models that cost nothing, and nobody said what {model} costs. An owner says it in the settings, under Models."
    );
    Problem::conflict("price_unknown", sentence)
}

/// A model plugin the workspace can use now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedModel {
    /// The plugin.
    pub plugin: PartId,
    /// How a person calls it.
    pub title: String,
    /// The text does not leave this computer, so it costs nothing.
    pub on_this_computer: bool,
}

/// One line of the choice.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    /// The model that does it. Without one it is that of Ever SI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<ModelName>,
    /// The one that is asked when the first does not answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<ModelName>,
}

/// Everything the owners chose, as it counts for one question.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// For every project of the workspace.
    pub workspace: BTreeMap<Work, Choice>,
    /// For the project of the question.
    pub project: BTreeMap<Work, Choice>,
    /// The models that may be used. None: every one that is connected.
    pub allowed: Option<Vec<ModelName>>,
    /// Only models that cost nothing.
    pub only_free: bool,
    /// What an owner wrote about the cost.
    pub prices: BTreeMap<ModelName, ModelPrice>,
}

impl Choices {
    /// The model for a question, from the models that are connected, the first one connected first.
    ///
    /// The model of the question goes first. Then come the lines of the project and of the workspace for this work, and
    /// after them those of Ever SI, which every other work follows. Then what the part asks by itself, then the first one
    /// connected.
    pub fn choose(
        &self,
        ask: &ModelAsk,
        connected: &[ConnectedModel],
    ) -> Result<ModelAnswer, Problem> {
        if let Some(named) = &ask.named {
            return Ok(ModelAnswer {
                first: self.may_be_used(named, connected)?,
                second: None,
                chosen_by: ChosenBy::Question,
            });
        }
        let line =
            |of: &'_ BTreeMap<Work, Choice>, work| of.get(&work).cloned().unwrap_or_default();
        let (own, usual) = (
            line(&self.project, ask.work),
            line(&self.workspace, ask.work),
        );
        // Whoever chose a model for a project chose the whole line, so the second one of the workspace is not asked.
        let second = match &own.first {
            Some(_) => own.second,
            None => own.second.or(usual.second),
        };
        let lines = [
            (own.first, ChosenBy::Project),
            (usual.first, ChosenBy::Workspace),
            (line(&self.project, Work::Chat).first, ChosenBy::Project),
            (line(&self.workspace, Work::Chat).first, ChosenBy::Workspace),
            (ask.usual.clone(), ChosenBy::Usual),
        ];
        let chosen = lines
            .into_iter()
            .find_map(|(model, by)| model.map(|model| (model, by)));
        let (first, chosen_by) = match chosen {
            Some((model, by)) => (self.may_be_used(&model, connected)?, by),
            None => (self.first_connected(connected)?, ChosenBy::First),
        };
        let second = second
            .and_then(|second| self.may_be_used(&second, connected).ok())
            .filter(|second| second.name != first.name);
        Ok(ModelAnswer {
            first,
            second,
            chosen_by,
        })
    }

    /// What a model costs, when somebody said it.
    #[must_use]
    pub fn price(&self, model: &ModelName, connected: &[ConnectedModel]) -> Option<ModelPrice> {
        let here = || {
            let mut connected = connected.iter();
            connected.any(|one| one.plugin == model.plugin && one.on_this_computer)
        };
        let written = self.prices.get(model).copied();
        written.or_else(|| here().then_some(ModelPrice::NOTHING))
    }

    /// The model as it may be used, or why not. For a name without a model the list says which models of the plugin may
    /// be used, so the first of them is taken.
    pub fn may_be_used(
        &self,
        name: &ModelName,
        connected: &[ConnectedModel],
    ) -> Result<ChosenModel, Problem> {
        let candidates: Vec<&ModelName> = match &self.allowed {
            Some(list) if !list.contains(name) => list
                .iter()
                .filter(|one| name.model.is_none() && one.plugin == name.plugin)
                .collect(),
            _ => vec![name],
        };
        let mut refused = None;
        for name in candidates {
            let price = self.price(name, connected);
            let refusal = match price {
                _ if !self.only_free => None,
                None => Some(price_unknown(called(name, connected))),
                Some(price) if price.is_nothing() => None,
                Some(_) => Some(costs_money(called(name, connected))),
            };
            let Some(refusal) = refusal else {
                let name = name.clone();
                return Ok(ChosenModel { name, price });
            };
            refused.get_or_insert(refusal);
        }
        Err(refused.unwrap_or_else(|| not_allowed(called(name, connected))))
    }

    fn first_connected(&self, connected: &[ConnectedModel]) -> Result<ChosenModel, Problem> {
        let mut refused = None;
        for one in connected {
            match self.may_be_used(&ModelName::of(one.plugin.clone()), connected) {
                Ok(model) => return Ok(model),
                Err(why) => _ = refused.get_or_insert(why),
            }
        }
        Err(refused.unwrap_or_else(no_model))
    }
}

/// What a person calls a model: its own name, else the title of its plugin.
#[must_use]
pub fn called<'a>(name: &'a ModelName, connected: &'a [ConnectedModel]) -> &'a str {
    let title = || {
        let mut connected = connected.iter();
        let plugin = connected.find(|one| one.plugin == name.plugin);
        plugin.map_or(name.plugin.as_str(), |plugin| plugin.title.as_str())
    };
    name.model.as_deref().unwrap_or_else(title)
}

#[cfg(test)]
mod tests;
