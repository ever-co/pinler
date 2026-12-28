// SPDX-License-Identifier: Apache-2.0
//! From an event to its alerts: one consumer for each event the kinds of the build wait for. Every enabled rule of the
//! project for a kind the event raises gets one alert; a rule that is paused gets none. A kind that needs no rule gets
//! one for the inbox with its first event. The same event twice, or a run that raises the same rule twice, leaves one
//! alert.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::{EventType, TaskName};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_events::{ConsumerDecl, EventEnvelope, EventHandler};
use ever_pinler_jobs::JobError;
use ever_pinler_module_api::{AlertDecl, AlertKinds, ModuleContext, Occasion};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::{PreviousAsked, Research, RunId, RunStatus};
use sea_orm::ActiveValue::Set;
use sea_orm::EntityTrait as _;
use sea_orm::sea_query::OnConflict;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::channels::INBOX;
use crate::deliver;
use crate::domain::rank::{Moved, moved, position};
use crate::rules::{self, Wanted};
use crate::tables::{Delivery, entry};

/// The one kind whose alert compares a run with the run before it.
pub(crate) const RANK_CHANGED: &str = "rank-changed";

/// The sentence of an event whose data is not what its type says, for the log.
const MALFORMED: &str = "The research alert event is malformed.";

/// A consumer for each event a kind of the build waits for, named after the event.
pub(crate) fn consumers(kinds: &Arc<AlertKinds>) -> Vec<ConsumerDecl<ModuleContext>> {
    let each = kinds.events().into_iter().filter_map(|event| {
        let name = format!("raise-on-{}", event.as_str().replace('.', "-"));
        let name = TaskName::parse(name).ok()?;
        let handler = Raise {
            kinds: Arc::clone(kinds),
            event: event.clone(),
        };
        Some(ConsumerDecl {
            name,
            event,
            handler: Arc::new(handler),
        })
    });
    each.collect()
}

/// Raises the alerts of one event.
pub(crate) struct Raise {
    pub(crate) kinds: Arc<AlertKinds>,
    pub(crate) event: EventType,
}

#[async_trait]
impl EventHandler<ModuleContext> for Raise {
    async fn handle(&self, cx: &ModuleContext, envelope: &EventEnvelope) -> Result<(), JobError> {
        let Some(scope) = envelope.scope() else {
            return Ok(());
        };
        for declared in self.kinds.on(&self.event) {
            let read = declared.decl.occasion(envelope);
            let occasion = read.map_err(|why| JobError::Permanent(format!("{MALFORMED} {why}")))?;
            if let Some(occasion) = occasion {
                raise(cx, &scope, envelope, &declared.decl, &occasion).await?;
            }
        }
        Ok(())
    }
}

/// What a rank change adds to its alert.
struct Compared {
    earlier_run: Uuid,
    moved: Moved,
}

async fn raise(
    cx: &ModuleContext,
    scope: &TenantScope,
    envelope: &EventEnvelope,
    decl: &AlertDecl,
    occasion: &Occasion,
) -> Result<(), JobError> {
    let kind = &decl.kind;
    let asked = cx.txn(scope).await?;
    if decl.without_a_rule {
        let inbox = Wanted {
            id: cx.ids().next(),
            project: occasion.project,
            kind: kind.as_str(),
            channel: INBOX,
            now: cx.now(),
        };
        rules::create(&asked, inbox).await?;
    }
    let wanted = rules::enabled_for(&asked, occasion.project, kind.as_str()).await?;
    asked.commit().await?;
    if wanted.is_empty() {
        return Ok(());
    }
    let compared = if kind.as_str() == RANK_CHANGED {
        let Some(compared) = rank_change(cx, scope, occasion).await? else {
            return Ok(());
        };
        Some(compared)
    } else {
        None
    };
    let txn = cx.txn(scope).await?;
    let now = cx.now();
    let observed = occasion.at.unwrap_or(envelope.occurred_at);
    let rows = rules::enabled_for(&txn, occasion.project, kind.as_str()).await?;
    for rule in rows {
        let id = cx.ids().next();
        let to_outside = rule.channel != INBOX;
        // A channel outside of Pinler reaches the whole workspace, so what is for one person stays in the inbox.
        if to_outside && occasion.person.is_some() {
            continue;
        }
        let row = alert_of(
            &Raised {
                id,
                event: envelope.id.uuid(),
                occasion,
                observed,
                now,
                compared: compared.as_ref(),
            },
            &rule,
        );
        // The same event, or another event of the same run, gives the rule no second alert.
        let once = OnConflict::new().do_nothing().to_owned();
        let inserted = entry::Entity::insert(row)
            .on_conflict(once)
            .exec_without_returning(txn.conn())
            .await?;
        if inserted > 0 && to_outside {
            cx.jobs().add(&txn, deliver::of_alert(id)).await?;
        }
    }
    txn.commit().await?;
    Ok(())
}

/// Everything of an alert but its rule.
struct Raised<'a> {
    id: Uuid,
    event: Uuid,
    occasion: &'a Occasion,
    observed: OffsetDateTime,
    now: OffsetDateTime,
    compared: Option<&'a Compared>,
}

/// The alert of one rule: delivered at once to the inbox, queued for any other channel.
fn alert_of(raised: &Raised<'_>, rule: &crate::tables::rule::Model) -> entry::ActiveModel {
    let to_inbox = rule.channel == INBOX;
    let delivery = if to_inbox {
        Delivery::Delivered
    } else {
        Delivery::Queued
    };
    let place = |place: u32| i32::try_from(place).ok();
    let moved = raised.compared.map(|compared| compared.moved);
    entry::ActiveModel {
        id: Set(raised.id),
        project_id: Set(raised.occasion.project),
        rule_id: Set(rule.id),
        event_id: Set(raised.event),
        run_id: Set(raised.occasion.run),
        earlier_run_id: Set(raised.compared.map(|compared| compared.earlier_run)),
        kind: Set(rule.kind.clone()),
        channel: Set(rule.channel.clone()),
        previous_position: Set(moved.and_then(|moved| place(moved.previous))),
        current_position: Set(moved.and_then(|moved| place(moved.current))),
        observed_at: Set(moved.map_or(raised.observed, |moved| moved.at)),
        read_at: Set(None),
        delivery: Set(delivery),
        attempts: Set(0),
        delivered_at: Set(to_inbox.then_some(raised.now)),
        person_id: Set(raised.occasion.person),
        details: Set(Some(raised.occasion.details.clone()).filter(|lines| !lines.is_empty())),
        workspace_id: Set(rule.workspace_id),
        created_at: Set(raised.now),
        updated_at: Set(raised.now),
    }
}

/// The change of place of a completed run against the completed run before it in its series, when there is one.
async fn rank_change(
    cx: &ModuleContext,
    scope: &TenantScope,
    occasion: &Occasion,
) -> Result<Option<Compared>, JobError> {
    let Some(run) = occasion.run.map(RunId) else {
        return Ok(None);
    };
    let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
        return Ok(None);
    };
    let research = cx.service::<dyn Research>(scope).await?;
    let call = cx.call(&workspace);
    let headers = research.runs(&call, vec![run]).await?;
    let Some(header) = headers.into_iter().next() else {
        return Ok(None);
    };
    let (RunStatus::Completed, Some(before)) = (header.status, header.completed_at) else {
        return Ok(None);
    };
    let Ok(now) = research.rank_evidence(&call, run).await? else {
        return Ok(None);
    };
    let Some(current) = position(&now) else {
        return Ok(None);
    };
    let asked = PreviousAsked {
        project: ProjectId::from(occasion.project),
        series: header.series,
        before,
    };
    let Ok(Some(earlier_run)) = research.previous_completed(&call, asked).await? else {
        return Ok(None);
    };
    let Ok(earlier) = research.rank_evidence(&call, earlier_run.id).await? else {
        return Ok(None);
    };
    let earlier_position = position(&earlier);
    let found = moved(earlier_position.as_ref(), Some(&current));
    Ok(found.map(|moved| Compared {
        earlier_run: earlier_run.id.uuid(),
        moved,
    }))
}

#[cfg(test)]
pub(crate) mod tests;
