// SPDX-License-Identifier: Apache-2.0
//! What the operations on models answer and take.

use ever_pinler_connections_api::models as contract;
use ever_pinler_connections_api::models::{ChosenModel, ModelName, ModelPrice};
use ever_pinler_core::name::PartId;
use ever_pinler_model_api::DataPolicy;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

const MICROS: f64 = 1_000_000.0;

/// Whose choice.
#[derive(Debug, Clone, Copy, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ProjectQuery {
    /// The project that differs from its workspace. Without it the choice is that of the workspace.
    #[serde(default)]
    #[param(required = false, nullable = false)]
    pub(crate) project: Option<Uuid>,
}

/// A kind of work a model does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ModelWork)]
pub(crate) enum Work {
    /// Ever SI.
    Chat,
    Assistants,
    /// Texts, drafts, articles.
    Writing,
    /// Sorting and short answers.
    Sorting,
}

impl From<contract::Work> for Work {
    fn from(work: contract::Work) -> Self {
        match work {
            contract::Work::Chat => Self::Chat,
            contract::Work::Assistants => Self::Assistants,
            contract::Work::Writing => Self::Writing,
            contract::Work::Sorting => Self::Sorting,
        }
    }
}

impl From<Work> for contract::Work {
    fn from(work: Work) -> Self {
        match work {
            Work::Chat => Self::Chat,
            Work::Assistants => Self::Assistants,
            Work::Writing => Self::Writing,
            Work::Sorting => Self::Sorting,
        }
    }
}

/// One model of one plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ModelReference)]
pub(crate) struct Reference {
    /// The plugin that asks the service.
    #[schema(min_length = 1, max_length = 96)]
    pub(crate) plugin: String,
    /// What the service calls the model. Null is the one the plugin takes by itself.
    #[serde(default)]
    #[schema(min_length = 1, max_length = 200)]
    pub(crate) model: Option<String>,
}

impl From<ModelName> for Reference {
    fn from(name: ModelName) -> Self {
        Self {
            plugin: name.plugin.to_string(),
            model: name.model,
        }
    }
}

impl Reference {
    /// The name, unless the plugin could not be one.
    pub(crate) fn name(self) -> Option<ModelName> {
        let plugin = PartId::parse(self.plugin).ok()?;
        Some(ModelName {
            plugin,
            model: self.model,
        })
    }
}

/// What a million units of text cost.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ModelPrice)]
pub(crate) struct Price {
    /// In US dollars, of the text that goes in.
    input_usd: f64,
    /// In US dollars, of the text that comes out.
    output_usd: f64,
    /// The day an owner wrote it down. Null for a model on this computer, which costs nothing.
    #[serde(with = "day::option")]
    #[schema(value_type = Option<String>, format = Date)]
    written_on: Option<Date>,
}

#[expect(
    clippy::cast_precision_loss,
    reason = "no price comes near the numbers a float cannot hold"
)]
fn dollars(micros: u64) -> f64 {
    micros as f64 / MICROS
}

/// Millionths of a dollar, for a price that was checked.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a price is from 0 to a million dollars when it gets here"
)]
pub(crate) fn micros(dollars: f64) -> u64 {
    (dollars * MICROS).round() as u64
}

impl From<ModelPrice> for Price {
    fn from(price: ModelPrice) -> Self {
        Self {
            input_usd: dollars(price.input),
            output_usd: dollars(price.output),
            written_on: price.written_on,
        }
    }
}

/// A model that is asked.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ModelInUse)]
pub(crate) struct InUse {
    model: Reference,
    /// Null when nobody said what it costs. That is not the same as nothing.
    price: Option<Price>,
}

impl From<ChosenModel> for InUse {
    fn from(chosen: ChosenModel) -> Self {
        Self {
            model: chosen.name.into(),
            price: chosen.price.map(Price::from),
        }
    }
}

/// Who chose the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ModelChosenBy)]
pub(crate) enum ChosenBy {
    /// An owner, for this project.
    Project,
    /// An owner, for the workspace.
    Workspace,
    /// Nobody. A part that keeps a model of its own asks that one, every other part the first one connected.
    Nobody,
}

impl From<contract::ChosenBy> for ChosenBy {
    fn from(by: contract::ChosenBy) -> Self {
        match by {
            contract::ChosenBy::Project => Self::Project,
            contract::ChosenBy::Workspace => Self::Workspace,
            contract::ChosenBy::Question
            | contract::ChosenBy::Usual
            | contract::ChosenBy::First => Self::Nobody,
        }
    }
}

/// One line of the choice, and what comes of it.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ModelChoiceLine)]
pub(crate) struct Line {
    pub(crate) work: Work,
    /// What an owner chose here. Null follows the workspace, and there Ever SI.
    pub(crate) first: Option<Reference>,
    /// What is asked when the first does not answer. Null: nothing.
    pub(crate) second: Option<Reference>,
    /// The model that is asked now. Null when the sentence says why there is none.
    pub(crate) uses: Option<InUse>,
    /// The second one that is asked now.
    pub(crate) then_uses: Option<InUse>,
    pub(crate) chosen_by: Option<ChosenBy>,
    /// Why no model is asked.
    pub(crate) refused: Option<String>,
}

/// What a model costs.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ModelPriceLine)]
pub(crate) struct PriceLine {
    pub(crate) model: Reference,
    pub(crate) price: Price,
}

/// Which model does what.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ModelChoices)]
pub(crate) struct Choices {
    /// The project it is about, or null for the workspace.
    pub(crate) project: Option<Uuid>,
    /// One line for each kind of work.
    pub(crate) lines: Vec<Line>,
    /// The models this workspace may use. Null: every connected one.
    pub(crate) allowed: Option<Vec<Reference>>,
    /// Only models that cost nothing.
    pub(crate) only_free: bool,
    /// What an owner wrote about the cost.
    pub(crate) prices: Vec<PriceLine>,
    /// When it was changed last, or null.
    #[serde(with = "ever_pinler_core::moment::option")]
    pub(crate) changed_at: Option<OffsetDateTime>,
}

/// One line to save.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ModelChoiceLineInput)]
pub(crate) struct LineInput {
    pub(crate) work: Work,
    /// Left out, it follows the workspace, and there Ever SI.
    #[serde(default)]
    pub(crate) first: Option<Reference>,
    /// Ever SI has none: it says when its model does not answer.
    #[serde(default)]
    pub(crate) second: Option<Reference>,
}

/// A price to write down.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ModelPriceInput)]
pub(crate) struct PriceInput {
    pub(crate) model: Reference,
    /// In US dollars for a million units of text that go in. 0 is nothing.
    #[schema(minimum = 0, maximum = 1_000_000)]
    pub(crate) input_usd: f64,
    /// The same for what comes out.
    #[schema(minimum = 0, maximum = 1_000_000)]
    pub(crate) output_usd: f64,
}

/// The whole choice, in place of the one before. For a project it is only `lines`: the list, the switch and the prices
/// belong to the workspace.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ModelChoicesInput)]
pub(crate) struct ChoicesInput {
    /// A kind of work that is left out follows.
    #[serde(default)]
    #[schema(max_items = 4)]
    pub(crate) lines: Vec<LineInput>,
    /// The models this workspace may use. Null or left out: every connected one.
    #[serde(default)]
    #[schema(max_items = 200)]
    pub(crate) allowed: Option<Vec<Reference>>,
    /// Only models that cost nothing.
    #[serde(default)]
    pub(crate) only_free: bool,
    #[serde(default)]
    #[schema(max_items = 200)]
    pub(crate) prices: Vec<PriceInput>,
}

/// Where the text of a question goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ModelGoesTo)]
pub(crate) enum GoesTo {
    ThisComputer,
    /// To a service, whose name stands beside it.
    Outside,
    HostedByEver,
}

impl From<&DataPolicy> for GoesTo {
    fn from(policy: &DataPolicy) -> Self {
        match policy {
            DataPolicy::ThisComputer => Self::ThisComputer,
            DataPolicy::Outside { .. } => Self::Outside,
            DataPolicy::HostedByEver => Self::HostedByEver,
        }
    }
}

/// A model of the workspace.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ConnectedModel)]
pub(crate) struct Offered {
    pub(crate) model: Reference,
    /// The name of the plugin.
    pub(crate) title: String,
    /// How the service calls the model, or the one the plugin takes by itself. Null when it does not say.
    pub(crate) name: Option<String>,
    /// How many units of text a question and its answer may have together.
    pub(crate) context_tokens: Option<u64>,
    /// Where the text goes. Null when the plugin does not say.
    pub(crate) goes_to: Option<GoesTo>,
    /// The service, when the text goes to one.
    pub(crate) service: Option<String>,
    /// Null when nobody said what it costs. That is not the same as nothing.
    pub(crate) price: Option<Price>,
    /// Why this workspace may not use it, or null when it may.
    pub(crate) refused: Option<String>,
}

/// A model plugin whose service did not list its models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ModelsNotListed)]
pub(crate) struct NotListed {
    pub(crate) plugin: String,
    pub(crate) title: String,
}

/// Every model the workspace connected.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ConnectedModels)]
pub(crate) struct ModelList {
    /// By plugin, in the order in which Ever SI takes the first one. The first of each plugin has no name of a model: it
    /// is the one the plugin takes by itself.
    pub(crate) models: Vec<Offered>,
    /// These did not answer, so only the model they take by themselves is in the list.
    pub(crate) not_listed: Vec<NotListed>,
}
