// SPDX-License-Identifier: Apache-2.0
//! The intent and the stage of prompts. A few seconds after prompts or the brand are saved, the model chosen with the
//! brand labels the prompts that wait, at most 100 in one call and within the daily cap. A label a person set is never
//! asked for, and a prompt whose text changed meanwhile waits for the next run.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Answer;
use ever_pinler_core::name::{JobKind, PartId};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob, RetrySchedule};
use ever_pinler_model_api::{ChatReply, ModelChat, ModelClient, ModelError};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::caps::one_more;
use crate::domain::labels::{MOST_PER_CALL, read, request};
use crate::settings::Caps;
use crate::store::calls::{self, CallEnd, reserve, used_today};
use crate::store::companies::{brand_row, chosen_judge};
use crate::store::pauses::paused_since;
use crate::store::prompts::{ModelLabels, waiting_labels, write_labels};
use crate::tables::kinds::{CallKind, CallOutcome};
use crate::tables::setup::prompt;

const LABEL_PROMPTS: JobKind = JobKind::from_static("label-prompts");
/// Nobody waits for the labels, but a call that hangs is given up.
const LONGEST: Duration = Duration::from_secs(120);
/// A paid call is never sent twice: the job tries once, and the prompts wait for the next save.
const NO_PAUSES: [Duration; 0] = [];
/// Saves close together, such as a paste and its first changes, share one call.
const GATHER: time::Duration = time::Duration::seconds(5);

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(LABEL_PROMPTS, LabelPrompts)
        .retry(RetrySchedule(Cow::Borrowed(&NO_PAUSES)))
        .limit(LONGEST)
}

/// The job that labels the waiting prompts of a project, after prompts of it or its brand were saved. One waits at a
/// time.
pub(crate) fn after_save(project: Uuid, now: OffsetDateTime) -> NewJob {
    NewJob::about(LABEL_PROMPTS, project)
        .key(project.to_string())
        .at(now + GATHER)
}

/// The job for prompts that still wait after a run: the rest of a long list, or prompts saved while it ran.
fn after_run(project: Uuid, run: &Job) -> NewJob {
    NewJob::about(LABEL_PROMPTS, project).key(format!("{project}:{}", run.id))
}

pub(crate) struct LabelPrompts;

#[async_trait]
impl JobHandler<ModuleContext> for LabelPrompts {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, project) = (job.scope()?, job.record()?);
        let Some(asking) = asking(cx, &scope, project).await? else {
            return Ok(());
        };
        let found = match cx.connected::<dyn ModelChat>(&scope, &asking.part).await {
            Ok(model) => model,
            Err(Unavailable::Failed(why)) => return Err(JobError::retry(why)),
            Err(_) => return Ok(()),
        };
        let Ok(client) = ModelClient::new(Ok(found)) else {
            return Ok(());
        };
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        let txn = cx.txn(&scope).await?;
        let now = cx.now();
        let call = reserve(
            &txn,
            cx.ids(),
            now,
            project,
            CallKind::Label,
            asking.part.as_str(),
        )
        .await?;
        // The model may take its time, so no connection waits with us.
        txn.commit().await?;
        let texts: Vec<&str> = asking.prompts.iter().map(|one| one.text.as_str()).collect();
        let question = request(&asking.brand, &texts, asking.model.as_deref());
        let answer = client.complete(&cx.call(&workspace), question).await;
        let (end, labels) = outcome(answer, &asking.prompts);
        let txn = cx.txn(&scope).await?;
        let now = cx.now();
        calls::finish(&txn, call, end, now).await?;
        write_labels(&txn, project, &labels, now).await?;
        let asked: BTreeSet<Uuid> = asking.prompts.iter().map(|one| one.id).collect();
        let still = waiting_labels(&txn, project, MOST_PER_CALL + asked.len()).await?;
        if still.iter().any(|one| !asked.contains(&one.id)) {
            cx.jobs().add(&txn, after_run(project, job)).await?;
        }
        txn.commit().await?;
        Ok(())
    }
}

/// What one run asks: the model, and the prompts in the order of the list.
struct Asking {
    part: PartId,
    model: Option<String>,
    brand: String,
    prompts: Vec<prompt::Model>,
}

/// The model and the waiting prompts, or none when nothing waits, the project is paused, no model was chosen or the cap
/// of the day is reached.
async fn asking(
    cx: &ModuleContext,
    scope: &TenantScope,
    project: Uuid,
) -> Result<Option<Asking>, JobError> {
    let caps: Caps = cx.settings(scope).await?;
    let txn = cx.txn(scope).await?;
    let used = used_today(&txn, CallKind::Label, cx.now()).await?;
    if one_more(used, caps.daily_cap(CallKind::Label), cx.now()).is_err() {
        return Ok(None);
    }
    if paused_since(&txn, project).await?.is_some() {
        return Ok(None);
    }
    let Some(brand) = brand_row(&txn, project).await? else {
        return Ok(None);
    };
    let Some((part, model)) = chosen_judge(&brand) else {
        return Ok(None);
    };
    let prompts = waiting_labels(&txn, project, MOST_PER_CALL).await?;
    if prompts.is_empty() {
        return Ok(None);
    }
    txn.commit().await?;
    Ok(Some(Asking {
        part,
        model,
        brand: brand.name,
        prompts,
    }))
}

/// How the call ended, and the labels of the prompts it answered for.
fn outcome(answer: Answer<ChatReply>, prompts: &[prompt::Model]) -> (CallEnd, Vec<ModelLabels>) {
    let reply = match answer {
        Ok(reply) => reply,
        Err(error) if ModelError::of(&error) == Some(ModelError::Refused) => {
            return (CallEnd::without_answer(CallOutcome::Refused), Vec::new());
        }
        Err(_) => return (CallEnd::without_answer(CallOutcome::Failed), Vec::new()),
    };
    let end = CallEnd {
        outcome: CallOutcome::Answered,
        answered_by: reply.model.clone(),
        input_tokens: reply.input_tokens,
        output_tokens: reply.output_tokens,
        price_micros: None,
    };
    let mut labels = Vec::new();
    for one in read(&reply.text, prompts.len()) {
        let Some(asked) = one.place.checked_sub(1).and_then(|at| prompts.get(at)) else {
            continue;
        };
        labels.push(ModelLabels {
            prompt: asked.id,
            key: asked.text_key.clone(),
            intent: one.intent,
            stage: one.stage,
        });
    }
    (end, labels)
}
