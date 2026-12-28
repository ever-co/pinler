// SPDX-License-Identifier: Apache-2.0
//! Sending an approved entry with the workspace's GitHub account: which entries Pinler may send, with which account, and
//! the pace of new entries. The steps on the host are those of the way in, `ways.rs`.

use ever_pinler_core::contract::{CallError, Failure};
use ever_pinler_core::name::PartId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_destination_api::{Automation, Method, PreparedChange};
use ever_pinler_http::ApiError;
use ever_pinler_module_api::ModuleContext;
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::build::source_part;
use crate::connection::Connection;
use crate::tables::event;
use crate::tables::kinds::State;

/// How many new entries one GitHub account opens in 24 hours, unless the operator sets another number.
pub(crate) const SENDS_PER_DAY: &str = "PINLER_SUBMISSION_SENDS_PER_DAY";
const DEFAULT_SENDS_PER_DAY: u32 = 1;
/// How many tries a send gets before a person has to look.
pub(crate) const SEND_ATTEMPTS: u64 = 5;
/// How long a try holds the entry: one cut short by a restart is taken up again after it.
pub(crate) const SEND_LEASE: Duration = Duration::minutes(2);
/// The kind of event that asks for a send. It names the account, so the pace counts it.
pub(crate) const REQUESTED: &str = "send-requested";

const NOT_APPROVED: &str = "Approve the entry before sending it.";
const OWN_PULL: &str = "This list asks contributors to open their own pull request or issue. Send it from your agent or by hand.";
const PULLS_ONLY: &str =
    "Pinler sends pull requests only. Publish this entry from your agent or by hand.";
const CONNECT_FIRST: &str = "Connect a GitHub account under Workspace providers before sending.";
/// What an entry says when a step failed without a sentence of its own.
pub(crate) const UNEXPECTED: &str = "Sending stopped on an unexpected error.";

/// The number of new entries a GitHub account opens in 24 hours. A setting that is not a whole number of at least one
/// counts as unset.
pub(crate) fn sends_per_day(setting: Option<&str>) -> u32 {
    let number = setting.and_then(|value| value.trim().parse::<f64>().ok());
    let whole = number.filter(|number| {
        number.is_finite() && *number >= 1.0 && number.fract().abs() < f64::EPSILON
    });
    whole.map_or(DEFAULT_SENDS_PER_DAY, |number| {
        format!("{number}").parse::<u32>().unwrap_or(u32::MAX)
    })
}

/// Whether Pinler may send the entry: true when it is sent again after an uncertain try.
pub(crate) fn may_send(state: State, change: Option<&PreparedChange>) -> Result<bool, Problem> {
    let retrying = state == State::Uncertain;
    if state != State::Approved && !retrying {
        return Err(conflict(NOT_APPROVED));
    }
    let automatic = change.is_some_and(|change| change.automation == Automation::Automatic);
    if !automatic {
        return Err(conflict(OWN_PULL));
    }
    let pulls = change.is_some_and(|change| change.method == Method::GithubPullRequest);
    if !pulls {
        return Err(conflict(PULLS_ONLY));
    }
    Ok(retrying)
}

fn conflict(sentence: impl Into<String>) -> Problem {
    Problem::conflict("submission_conflict", sentence)
}

/// The sentence when the account opened its share of new entries.
fn paced(limit: u32) -> Problem {
    let sentence = format!(
        "This GitHub account reached its limit of new entries: {limit} in 24 hours. Pinler paces new entries so a list never sees a burst from one person. Send this one tomorrow."
    );
    conflict(sentence)
}

/// The account that sends: the source-control plugin with its token, and the login GitHub named for it.
pub(crate) struct Account {
    pub(crate) part: PartId,
    pub(crate) login: String,
}

/// The connected GitHub account of the workspace, when it has a token and a login.
pub(crate) async fn account(
    cx: &ModuleContext,
    scope: &TenantScope,
) -> Result<Option<Account>, ApiError> {
    let part = source_part(cx, scope).await;
    let views = cx.parts().list(scope).await?;
    let mut views = views.into_iter();
    let view = views.find(|view| view.manifest.id == part && view.on);
    let connection = view.and_then(|view| Connection::of(view.account.as_ref()));
    let login = connection.and_then(|connection| connection.login);
    Ok(login.map(|login| Account { part, login }))
}

/// The account, or the old sentence when none is connected.
pub(crate) async fn connected(
    cx: &ModuleContext,
    scope: &TenantScope,
) -> Result<Account, ApiError> {
    let found = account(cx, scope).await?;
    found.ok_or_else(|| conflict(CONNECT_FIRST).into())
}

/// Refuses a new entry once the account asked for its share in the last 24 hours, in this workspace.
pub(crate) async fn check_pace(
    txn: &TenantTxn,
    login: &str,
    limit: u32,
    now: OffsetDateTime,
) -> Result<(), ApiError> {
    let since = now - Duration::days(1);
    let asked = event::Entity::find()
        .filter(event::Column::Kind.eq(REQUESTED))
        .filter(event::Column::CreatedAt.gte(since))
        .all(txn.conn())
        .await?;
    let by_login = asked.iter().filter(|event| event.detail["login"] == login);
    if by_login.count() < usize::try_from(limit).unwrap_or(usize::MAX) {
        return Ok(());
    }
    Err(paced(limit).into())
}

/// When the person asked for the send that runs now.
pub(crate) async fn requested_at(
    txn: &TenantTxn,
    id: Uuid,
) -> Result<Option<OffsetDateTime>, DbErr> {
    let asked = event::Entity::find()
        .filter(event::Column::SubmissionId.eq(id))
        .filter(event::Column::Kind.eq(REQUESTED))
        .all(txn.conn())
        .await?;
    Ok(asked.iter().map(|event| event.created_at).max())
}

/// How many tries failed since the send was asked for.
pub(crate) async fn failures_since(
    txn: &TenantTxn,
    id: Uuid,
    since: OffsetDateTime,
) -> Result<u64, DbErr> {
    let failed = event::Entity::find()
        .filter(event::Column::SubmissionId.eq(id))
        .filter(event::Column::Kind.eq("send-failed"))
        .filter(event::Column::CreatedAt.gte(since))
        .all(txn.conn())
        .await?;
    Ok(failed.len() as u64)
}

/// The branch of one send: its own for every submission, so a list declined before never answers for a new send.
pub(crate) fn send_branch(change: &PreparedChange, submission: &str) -> String {
    let branch = change.branch.as_deref().unwrap_or("pinler/add");
    let short: String = submission.chars().take(8).collect();
    format!("{branch}-{short}")
}

/// A step that failed, and whether a later try may work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StepFailure {
    pub(crate) message: String,
    pub(crate) retry: bool,
}

impl From<CallError> for StepFailure {
    fn from(error: CallError) -> Self {
        let retry = error.kind == Failure::Retry;
        let message = error.person.unwrap_or_else(|| UNEXPECTED.to_owned());
        Self { message, retry }
    }
}

impl From<ApiError> for StepFailure {
    /// A read that failed on the way: a host that answered badly may answer later, anything else needs a person.
    fn from(error: ApiError) -> Self {
        let retry = error.problem.status == 502;
        Self {
            message: error.problem.message,
            retry,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pace_is_one_new_entry_a_day_unless_a_whole_number_is_set() {
        assert_eq!(sends_per_day(None), 1);
        assert_eq!(sends_per_day(Some("5")), 5);
        assert_eq!(sends_per_day(Some(" 3 ")), 3);
        for unusable in ["0", "-2", "1.5", "soon", "inf", "NaN", ""] {
            assert_eq!(sends_per_day(Some(unusable)), 1, "{unusable}");
        }
    }
}
