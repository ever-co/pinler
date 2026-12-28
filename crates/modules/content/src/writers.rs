// SPDX-License-Identifier: Apache-2.0
//! The writing models of a workspace: the ones it can connect, and the one it asks. A person names the model, and the
//! rules the owners made for models count for it: which may be used, and what they cost.

use ever_pinler_connections_api::models::{
    ChosenModel, ModelAsk, ModelName, ModelPrice, Models, Work,
};
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::PartId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_model_api::{ChatRequest, ModelChat, ModelClient};
use ever_pinler_module_api::{ModuleContext, PartState, Unavailable};
use ever_pinler_projects_api::ProjectId;

const NO_WRITER: &str = "Writing model was not found.";
const UNREAD: &str = "Which models this workspace may use could not be read, so no model was asked. Try again later.";
/// Millionths in one.
const MICROS: f64 = 1_000_000.0;

/// A model that may write in this workspace.
#[derive(Debug)]
pub(crate) struct Writer {
    pub(crate) model: ModelClient,
    /// What the service calls the model, when the owners allow only this one of the plugin.
    name: Option<String>,
    price: Option<ModelPrice>,
}

impl Writer {
    /// The request with the model it goes to.
    pub(crate) fn addressed(&self, request: ChatRequest) -> ChatRequest {
        ChatRequest {
            model: self.name.clone(),
            ..request
        }
    }

    /// The most an answer to this request costs in US dollars. None when nobody said what the model costs. A text has
    /// fewer tokens than bytes, so the bytes are more than the model counts.
    #[expect(
        clippy::cast_precision_loss,
        reason = "no price comes near the numbers a float cannot hold"
    )]
    pub(crate) fn most_usd(&self, request: &ChatRequest) -> Option<f64> {
        let price = self.price?;
        let texts: usize = request.messages.iter().map(|one| one.content.len()).sum();
        let schema = request
            .schema
            .as_ref()
            .map_or(0, |one| one.to_string().len());
        let sent = (texts + schema) as f64 * price.input as f64;
        let answered = f64::from(request.max_tokens) * price.output as f64;
        // The prices are millionths of a dollar for a million tokens. The page shows no less than a hundredth of a cent.
        let ten_thousandths = (sent + answered) / MICROS / MICROS * 10_000.0;
        Some(ten_thousandths.ceil() / 10_000.0)
    }
}

/// Why a model cannot be asked.
#[derive(Debug)]
pub(crate) enum NoWriter {
    /// What a person reads.
    Refused(Problem),
    /// The rules of the workspace for models could not be read.
    Unread(String),
    /// The server could not find out.
    Failed(String),
}

impl NoWriter {
    /// The sentence an attempt ends with, or what only the server reads.
    pub(crate) fn told(self) -> Result<String, String> {
        match self {
            Self::Refused(problem) => Ok(problem.message),
            Self::Unread(_) => Ok(UNREAD.to_owned()),
            Self::Failed(why) => Err(why),
        }
    }
}

/// What a person reads when the rules for models could not be read.
pub(crate) fn unread() -> Problem {
    Problem::unavailable("models_unread", UNREAD)
}

/// The writing models this installation offers, with what this workspace connected.
pub(crate) async fn writers(
    cx: &ModuleContext,
    scope: &TenantScope,
) -> Result<Vec<PartState>, Unavailable> {
    cx.plugins::<dyn ModelChat>(scope).await
}

/// The model with this id, when the workspace connected it and may use it for this project.
pub(crate) async fn writer(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    project: ProjectId,
    id: &str,
) -> Result<Writer, NoWriter> {
    let failed = |why: Unavailable| NoWriter::Failed(why.to_string());
    let no_writer = || NoWriter::Refused(Problem::not_found(NO_WRITER));
    let states = writers(cx, scope).await.map_err(failed)?;
    let is_asked =
        |state: &PartState| state.manifest.id.as_str() == id || state.manifest.saved_id() == id;
    let state = states.into_iter().find(is_asked).ok_or_else(no_writer)?;
    let part = &state.manifest.id;
    let model = match cx.connected::<dyn ModelChat>(scope, part).await {
        Ok(model) => ModelClient::new(Ok(model)).map_err(|error| NoWriter::Failed(error.log))?,
        Err(Unavailable::NotConnected) => return Err(not_connected(&state.manifest.title)),
        Err(Unavailable::NotInstalled | Unavailable::SwitchedOff) => return Err(no_writer()),
        Err(why @ Unavailable::Failed(_)) => return Err(failed(why)),
    };
    let chosen = allowed(cx, scope, call, project, part.clone()).await?;
    let price = chosen.as_ref().and_then(|chosen| chosen.price);
    Ok(Writer {
        model,
        name: chosen.and_then(|chosen| chosen.name.model),
        price,
    })
}

/// The model as the owners allow it, or none where this installation keeps no rules for models.
async fn allowed(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    project: ProjectId,
    part: PartId,
) -> Result<Option<ChosenModel>, NoWriter> {
    let models = match cx.service::<dyn Models>(scope).await {
        Ok(models) => models,
        Err(Unavailable::NotInstalled) => return Ok(None),
        Err(why) => return Err(NoWriter::Unread(why.to_string())),
    };
    let ask = ModelAsk::new(Work::Writing);
    let ask = ask.project(project).named(ModelName::of(part));
    match models.choose(call, ask).await {
        Ok(Ok(answer)) => Ok(Some(answer.first)),
        Ok(Err(refused)) => Err(NoWriter::Refused(refused)),
        Err(error) => Err(NoWriter::Unread(error.log)),
    }
}

/// The sentence names the model the person has to connect.
fn not_connected(title: &str) -> NoWriter {
    let sentence = format!("Connect {title} with an API key first.");
    NoWriter::Refused(Problem::conflict("writer_not_connected", sentence))
}
