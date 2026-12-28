// SPDX-License-Identifier: Apache-2.0
//! The send of an entry a person asked Pinler to send. Each request queues one job. A try that may work later keeps
//! the entry sending and queues the next try after the lease, up to five tries; anything else needs the person to
//! look. A send that finds the account gone stops and gives the entry back.

use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::moment;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_destination_api::{FileOver, Receipt, SendAsked};
use ever_pinler_destinations::handoff::NO_ROUTE;
use ever_pinler_http::ApiError;
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_source_control_api::{SourceClient, SourceControl};
use sea_orm::ActiveValue::Set;
use sea_orm::EntityTrait as _;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::approval::Approval;
use crate::build::{Built, Draft, Readers};
use crate::catalogue::{destinations, playbook};
use crate::entries::{Happened, Rebuild, change_of, moved, rebuilt, write_receipt};
use crate::profiles;
use crate::schedule::follow_later;
use crate::sending::{self, Account, SEND_ATTEMPTS, SEND_LEASE, StepFailure};
use crate::tables::entry;
use crate::tables::kinds::{Route, State};
use crate::ways::{sender, way_in};

const SEND: JobKind = JobKind::from_static("send-submission");
/// A send forks, branches, writes and opens: a handful of calls to the host.
const LONGEST: Duration = Duration::from_secs(120);
const DISCONNECTED: &str =
    "The GitHub account was disconnected before the entry went out. Connect it again, then send.";
const REVIEW_AGAIN: &str = "The list changed since you approved this entry. Review it again.";
/// What the log says when a send could not run, as before.
const NOT_SENT: &str =
    "An approved submission could not be sent. It is tried again at the next interval.";

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(SEND, SendEntry).limit(LONGEST)
}

/// The job of one try, named by the event that asked for it, so a repeated request queues it once.
pub(crate) fn job(entry: Uuid, asked_by: Uuid) -> NewJob {
    NewJob::about(SEND, entry).key(format!("{entry}:{asked_by}"))
}

/// The send of one entry.
pub(crate) struct SendEntry;

#[async_trait]
impl JobHandler<ModuleContext> for SendEntry {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        // A workspace that is gone takes its entries with it.
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        let txn = cx.txn(&scope).await?;
        let row = entry::Entity::find_by_id(id).one(txn.conn()).await?;
        let asked_at = sending::requested_at(&txn, id).await?;
        txn.rollback().await?;
        let Some(row) = row.filter(|row| row.state == State::Sending) else {
            return Ok(());
        };
        let requested_at = asked_at.unwrap_or_else(|| cx.now());
        let sent = Sending {
            cx,
            scope: &scope,
            workspace: &workspace,
            row: &row,
            requested_at,
        };
        if let Err(error) = sent.run().await {
            tracing::warn!("{NOT_SENT}");
            return Err(error);
        }
        Ok(())
    }

    /// A send that gave up leaves the entry uncertain for a person to send again. Pinler then looks first for what an
    /// earlier try opened.
    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let row = entry::Entity::find_by_id(id).one(txn.conn()).await?;
        let Some(row) = row.filter(|row| row.state == State::Sending) else {
            txn.rollback().await?;
            return Ok(());
        };
        let change = entry::ActiveModel {
            state: Set(State::Uncertain),
            error: Set(Some(sending::UNEXPECTED.to_owned())),
            ..Default::default()
        };
        let happened = Happened::new("send-failed")
            .with("message", json!(sending::UNEXPECTED))
            .with("retry", Value::Bool(false));
        moved(&txn, &row, change, happened, cx.ids().next(), cx.now()).await?;
        txn.commit().await?;
        Ok(())
    }
}

/// One try of a send.
struct Sending<'a> {
    cx: &'a ModuleContext,
    scope: &'a TenantScope,
    workspace: &'a Workspace,
    row: &'a entry::Model,
    requested_at: time::OffsetDateTime,
}

/// How a try ended on the host.
enum Outcome {
    Sent(Receipt),
    Changed(Box<(Draft, Built, u32, u32)>),
    Failed(StepFailure),
    /// Pinler does not send now, for the reason the person reads.
    Stopped(&'static str),
}

impl Sending<'_> {
    async fn run(&self) -> Result<(), JobError> {
        let account = sending::account(self.cx, self.scope).await;
        let Some(account) = account.map_err(unready)? else {
            return self.stop(DISCONNECTED).await;
        };
        let source = self
            .cx
            .connected::<dyn SourceControl>(self.scope, &account.part);
        let source = match source.await {
            Ok(source) => source,
            Err(Unavailable::Failed(why)) => return Err(JobError::retry(why)),
            Err(_) => return self.stop(DISCONNECTED).await,
        };
        let client = SourceClient::new(source);
        let outcome = self.attempt(&client, &account).await?;
        match outcome {
            Outcome::Sent(receipt) => self.sent(&receipt, &account.login).await,
            Outcome::Changed(rebuild) => self.changed(*rebuild).await,
            Outcome::Failed(failure) => self.failed(failure).await,
            Outcome::Stopped(why) => self.stop(why).await,
        }
    }

    async fn attempt(&self, client: &SourceClient, account: &Account) -> Result<Outcome, JobError> {
        let Some(change) = change_of(self.row) else {
            return Ok(Outcome::Failed(StepFailure {
                message: sending::UNEXPECTED.to_owned(),
                retry: false,
            }));
        };
        let call = self.cx.call(self.workspace);
        let readers = Readers::new(self.cx, *self.scope, call.clone());
        let method = change.method;
        let asked = SendAsked {
            branch: sending::send_branch(&change, &self.row.id.to_string()),
            change,
            file: None,
            login: account.login.clone(),
            requested_at: moment::text(self.requested_at).unwrap_or_default(),
            heard: Vec::new(),
        };
        // Looking needs no plugin that sends, so what an earlier try opened is found while the plugin is off too.
        let Some(way) = way_in(self.cx, self.scope, method).await else {
            return Ok(Outcome::Stopped(NO_ROUTE));
        };
        match way.find_sent(&readers, client, &asked).await {
            Ok(Some(receipt)) => return Ok(Outcome::Sent(receipt)),
            Ok(None) => {}
            Err(error) => return Ok(Outcome::Failed(error.into())),
        }
        let way = match sender(self.cx, self.scope, &call, method).await {
            Ok(way) => way,
            Err(why) => return Ok(Outcome::Stopped(why)),
        };
        let txn = self.cx.txn(self.scope).await?;
        let profile = profiles::find(&txn, ProjectId::from(self.row.project_id)).await?;
        txn.rollback().await?;
        let catalogue = destinations(self.cx).map_err(|problem| unready(problem.into()))?;
        let Ok(playbook) = playbook(&catalogue, &self.row.destination_id) else {
            return Ok(Outcome::Failed(StepFailure {
                message: sending::UNEXPECTED.to_owned(),
                retry: false,
            }));
        };
        let Some(profile) = profile else {
            return Ok(Outcome::Failed(StepFailure {
                message: sending::UNEXPECTED.to_owned(),
                retry: false,
            }));
        };
        let draft = Draft {
            section: self.row.section.clone(),
            entry: self.row.entry_override.clone(),
            description: self.row.description_override.clone(),
        };
        let built = match readers.build(&playbook, &profile, &draft, true).await {
            Ok(built) => built,
            Err(error) => return Ok(Outcome::Failed(error.into())),
        };
        let approved = self.row.approved_hash.as_deref();
        let Some(approval) = Approval::of(approved, &built.prepared, &asked.branch) else {
            let revisions = (playbook.revision, profile.revision);
            return Ok(Outcome::Changed(Box::new((
                draft,
                built,
                revisions.0,
                revisions.1,
            ))));
        };
        let file = built.prepared.write.as_ref().map(|write| FileOver {
            path: write.path.clone(),
            content: write.content.clone(),
            original: built.list.clone(),
        });
        let asked = SendAsked {
            file,
            ..asked.clone()
        };
        let sent = way.send(&readers, client, approval, &asked).await;
        Ok(sent.map_or_else(|error| Outcome::Failed(error.into()), Outcome::Sent))
    }

    /// The entry went out: Pinler follows it from now on.
    async fn sent(&self, receipt: &Receipt, login: &str) -> Result<(), JobError> {
        let mut change = entry::ActiveModel {
            state: Set(State::Sent),
            route: Set(Some(Route::Connection)),
            error: Set(None),
            ..Default::default()
        };
        write_receipt(&mut change, receipt);
        let happened = Happened::new("sent")
            .with("route", json!("connection"))
            .with("receipt", json!(receipt))
            .with("login", json!(login));
        let txn = self.cx.txn(self.scope).await?;
        let saved = self.moved(&txn, change, happened).await?;
        if let Some(saved) = saved {
            follow_later(self.cx, &txn, &saved).await?;
        }
        txn.commit().await?;
        Ok(())
    }

    /// The list changed since the approval: the entry goes back to draft for a new look.
    async fn changed(&self, rebuild: (Draft, Built, u32, u32)) -> Result<(), JobError> {
        let (draft, built, destination_revision, profile_revision) = rebuild;
        let txn = self.cx.txn(self.scope).await?;
        let rebuild = Rebuild {
            kind: "changed",
            draft: &draft,
            built: &built,
            destination_revision,
            profile_revision,
            error: Some(REVIEW_AGAIN),
        };
        rebuilt(&txn, self.row, rebuild, self.cx.ids().next(), self.cx.now()).await?;
        txn.commit().await?;
        Ok(())
    }

    /// A try that failed. One that may work later keeps the entry sending, up to five tries.
    async fn failed(&self, failure: StepFailure) -> Result<(), JobError> {
        let txn = self.cx.txn(self.scope).await?;
        let failures = sending::failures_since(&txn, self.row.id, self.requested_at).await?;
        let exhausted = failures + 1 >= SEND_ATTEMPTS;
        let keep_trying = failure.retry && !exhausted;
        let state = if keep_trying {
            State::Sending
        } else {
            State::Uncertain
        };
        let change = entry::ActiveModel {
            state: Set(state),
            error: Set(Some(failure.message.clone())),
            ..Default::default()
        };
        let happened = Happened::new("send-failed")
            .with("message", json!(failure.message))
            .with("retry", Value::Bool(failure.retry));
        let event = self.cx.ids().next();
        let saved = moved(&txn, self.row, change, happened, event, self.cx.now()).await?;
        if saved.is_some() && keep_trying {
            let next = job(self.row.id, event).at(self.cx.now() + SEND_LEASE);
            self.cx.jobs().add(&txn, next).await?;
        }
        txn.commit().await?;
        Ok(())
    }

    /// The account is gone, or the way in is off: the entry goes back to approved, so the person can connect the account
    /// again or send the entry by hand.
    async fn stop(&self, why: &str) -> Result<(), JobError> {
        let change = entry::ActiveModel {
            state: Set(State::Approved),
            error: Set(Some(why.to_owned())),
            ..Default::default()
        };
        let txn = self.cx.txn(self.scope).await?;
        self.moved(&txn, change, Happened::new("send-stopped"))
            .await?;
        txn.commit().await?;
        Ok(())
    }

    async fn moved(
        &self,
        txn: &TenantTxn,
        change: entry::ActiveModel,
        happened: Happened,
    ) -> Result<Option<entry::Model>, JobError> {
        let event = self.cx.ids().next();
        let saved = moved(txn, self.row, change, happened, event, self.cx.now()).await?;
        Ok(saved)
    }
}

/// A read that failed before the send began: worth another try.
fn unready(error: ApiError) -> JobError {
    JobError::retry(error.log.unwrap_or(error.problem.message))
}
