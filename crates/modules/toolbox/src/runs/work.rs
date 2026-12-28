// SPDX-License-Identifier: Apache-2.0
//! Long work at a service. It is paid for with the call that started it, and asking how far it is costs nothing: so it is
//! asked about, without a budget, until the service gives a result, says that its work failed, or the longest time of the
//! tool is over. A question without an answer says nothing about the work and is asked again.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::DbErr;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_tool_runner_api::{PollRequest, RunAnswer, WORK_FAILED};
use time::{Duration, OffsetDateTime};

use super::calls::{After, LONGEST_CALL_SECONDS, Then, written, written_once};
use super::table::Model;
use super::{TOO_LONG, deadline, fail, is_free, request_again, settle};
use crate::connections;
use crate::library::Library;
use crate::operations::runner_for;
use crate::rates;

/// How long to wait after a question without an answer, when the service does not say.
const ASK_AGAIN_SECONDS: u64 = 30;
/// The longest any work may take, for a run that does not say.
const LONGEST_WORK: Duration = Duration::DAY;

/// Until when the service may go on with the work of a run.
fn time_of(run: &Model) -> OffsetDateTime {
    run.work_until.unwrap_or(run.started_at + LONGEST_WORK)
}

/// When the work of a run is asked about next: after the pause, and at the latest when its time is over.
pub(crate) fn next_question(
    run: &Model,
    pause_seconds: u64,
    now: OffsetDateTime,
) -> OffsetDateTime {
    let pause = Duration::seconds(i64::try_from(pause_seconds).unwrap_or(i64::MAX));
    let next = now.checked_add(pause);
    next.map_or(time_of(run), |next| next.min(time_of(run)))
}

/// Asks the service about the work of a run and writes what it says.
pub(crate) async fn ask(
    cx: &ModuleContext,
    workspace: &Workspace,
    mut run: Model,
) -> Result<Model, DbErr> {
    let (answer, was_free) = asked(cx, workspace, &run).await;
    let now = cx.now();
    let pause = match answer {
        Err(error) if error.code != WORK_FAILED => {
            tracing::info!(run = %run.id, code = %error.code, log = %error.log, "a question about work got no answer");
            Some(error.wait_seconds.unwrap_or(ASK_AGAIN_SECONDS))
        }
        answer => settle(&mut run, answer, now),
    };
    let after = goes_on(&mut run, pause, was_free, now);
    written(cx, run, after).await
}

/// Goes on with the work of a run whose last question ended without an answer.
pub(crate) async fn ask_anew(cx: &ModuleContext, mut run: Model) -> Result<Model, DbErr> {
    let after = goes_on(&mut run, Some(ASK_AGAIN_SECONDS), false, cx.now());
    written_once(cx, &run, after).await
}

/// What follows after a question: the next one after a pause, or the end of the run. Work whose time is over ends without
/// anybody knowing whether it was done.
fn goes_on(run: &mut Model, pause: Option<u64>, was_free: bool, now: OffsetDateTime) -> After {
    let then = Then::Queue;
    let Some(pause) = pause else {
        return After::MoveOn { was_free, then };
    };
    if now < time_of(run) {
        return After::AskAt(next_question(run, pause, now), then);
    }
    let late = CallError::permanent(
        TOO_LONG,
        "the work went on past the longest time of the tool",
    );
    let late = late.person("The service did not finish the work in time.");
    fail(run, &late, now);
    After::MoveOn { was_free, then }
}

/// What the service says about the work of a run, and whether that work was free.
async fn asked(
    cx: &ModuleContext,
    workspace: &Workspace,
    run: &Model,
) -> (Answer<RunAnswer>, bool) {
    let not_asked = |log: String| (Err(CallError::retry("not_asked", log)), false);
    let scope = TenantScope::for_workspace(workspace.id);
    let library = match Library::for_scope(cx, &scope).await {
        Ok(library) => library,
        Err(error) => return not_asked(error.to_string()),
    };
    let connected = match connections::of_scope(cx, &scope).await {
        Ok(connected) => connected,
        Err(error) => return not_asked(error.to_string()),
    };
    let rates = rates::today(cx).await;
    let request = request_again((&library.catalog, &connected, &rates), run);
    let Some((request, work)) = request.zip(run.work.clone()) else {
        return not_asked("the tool is not in the catalog any more".to_owned());
    };
    let was_free = is_free(run, &request.tool);
    let runner = match runner_for(cx, &scope, &request.tool).await {
        Ok(runner) => runner,
        Err(why) => return not_asked(why.to_string()),
    };
    let mut call = cx.call(workspace);
    call.deadline = deadline(LONGEST_CALL_SECONDS, cx.now());
    let question = PollRequest { run: request, work };
    (runner.poll(&call, question).await, was_free)
}
