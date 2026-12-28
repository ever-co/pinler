// SPDX-License-Identifier: Apache-2.0
//! One call of the project's writing model from a request: within the workspace's daily cap of its kind, written in the
//! module's ledger, and answered while the person waits. The writing model is the one of the newest set-up research
//! that gave a draft.

use ever_pinler_core::name::PartId;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::ApiResult;
use ever_pinler_model_api::{ChatReply, ChatRequest, ModelChat, ModelClient, ModelError};
use ever_pinler_module_api::ModuleContext;

use super::Opened;
use super::pause::refuse_while_paused;
use super::setup::cap_reached;
use crate::domain::caps::one_more;
use crate::settings::Caps;
use crate::store::calls::{self, CallEnd, reserve, used_today};
use crate::store::setups::latest_done;
use crate::tables::kinds::{CallKind, CallOutcome};

const NO_WRITER: &str = "This uses the writing model of the last set-up research that gave a draft. Run the set-up research with a writing model first.";
const REFUSED: &str = "The model refused to answer.";
const UNREACHABLE: &str = "The model could not be reached. Try again later.";

/// What one call is for: its kind in the ledger, and its name in the sentence of the daily cap.
#[derive(Debug, Clone, Copy)]
pub(super) struct Purpose {
    pub(super) kind: CallKind,
    pub(super) cap_name: &'static str,
}

/// Asks the writing model once. The transaction of the request is committed before the model is asked, so no
/// connection waits on it; the call counts under the cap from then on, whatever the answer.
pub(super) async fn ask_writer(
    cx: &ModuleContext,
    caller: &Principal,
    opened: Opened,
    purpose: Purpose,
    question: impl FnOnce(Option<&str>) -> ChatRequest,
) -> ApiResult<ChatReply> {
    refuse_while_paused(&opened).await?;
    let scope = TenantScope::of(caller);
    let caps: Caps = cx.settings(&scope).await?;
    let now = cx.now();
    let used = used_today(&opened.txn, purpose.kind, now).await?;
    if let Err(opens) = one_more(used, caps.daily_cap(purpose.kind), now) {
        return Err(cap_reached(purpose.cap_name, opens).into());
    }
    let no_writer = || Problem::conflict("no_writing_model", NO_WRITER);
    let chosen = latest_done(&opened.txn, opened.project).await?;
    let chosen = chosen.ok_or_else(no_writer)?;
    let part = PartId::parse(&chosen.plugin_id).map_err(|_| no_writer())?;
    let model = cx.connected::<dyn ModelChat>(&scope, &part).await;
    let client = ModelClient::new(Ok(model.map_err(|_| no_writer())?)).map_err(|_| no_writer())?;
    let call = reserve(
        &opened.txn,
        cx.ids(),
        now,
        opened.project,
        purpose.kind,
        part.as_str(),
    )
    .await?;
    opened.txn.commit().await?;
    let asked = question(chosen.chosen_model.as_deref());
    let answer = client.complete(&cx.call(&caller.workspace), asked).await;
    let (end, reply) = match answer {
        Ok(reply) => {
            let end = CallEnd {
                outcome: CallOutcome::Answered,
                answered_by: reply.model.clone(),
                input_tokens: reply.input_tokens,
                output_tokens: reply.output_tokens,
                price_micros: None,
            };
            (end, Ok(reply))
        }
        Err(error) if ModelError::of(&error) == Some(ModelError::Refused) => {
            let words = error.person.unwrap_or_else(|| REFUSED.to_owned());
            let refused = Problem::new(502, "model_refused", words);
            (CallEnd::without_answer(CallOutcome::Refused), Err(refused))
        }
        Err(_) => {
            let failed = Problem::new(502, "model_failed", UNREACHABLE);
            (CallEnd::without_answer(CallOutcome::Failed), Err(failed))
        }
    };
    let txn = cx.txn(&scope).await?;
    calls::finish(&txn, call, end, cx.now()).await?;
    txn.commit().await?;
    Ok(reply?)
}
