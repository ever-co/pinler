// SPDX-License-Identifier: Apache-2.0
//! The actions of a project: each recommendation of a completed run becomes open work, of priority medium unless the
//! supplier named another, with the title, reason and evidence of its recommendation. A person then decides about it,
//! and only a later run of the same measurement shows that it is done.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_research_provider_api::{Priority, Recommendation};
use ever_pinler_stable_json::canonical;
use sea_orm::ActiveValue::{NotSet, Set};
use sea_orm::sea_query::{Expr, OnConflict, Order};
use sea_orm::{
    ActiveValue, ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _,
    QuerySelect as _,
};
use serde_json::Value;
use time::format_description::well_known::{Iso8601, Rfc3339};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::tables::action::{self, Column, Entity};
use crate::tables::run::{self, Status};

/// The state of new work.
const OPEN: &str = "open";

fn priority_of(recommendation: &Recommendation) -> &'static str {
    match recommendation.priority {
        Some(Priority::High) => "high",
        Some(Priority::Low) => "low",
        Some(Priority::Medium) | None => "medium",
    }
}

/// Adds an open action for each recommendation of a run, once.
pub(crate) async fn add(
    cx: &ModuleContext,
    txn: &TenantTxn,
    run: &run::Model,
    recommendations: &[Recommendation],
    at: OffsetDateTime,
) -> Result<(), DbErr> {
    let rows: Vec<action::ActiveModel> = recommendations
        .iter()
        .zip(0..)
        .map(|(recommendation, ordinal)| {
            let evidence = recommendation
                .evidence
                .iter()
                .map(|index| Value::from(*index));
            action::ActiveModel {
                workspace_id: ActiveValue::Set(run.workspace_id),
                id: ActiveValue::Set(cx.ids().next()),
                project_id: ActiveValue::Set(run.project_id),
                run_id: ActiveValue::Set(run.id),
                ordinal: ActiveValue::Set(ordinal),
                title: ActiveValue::Set(recommendation.title.clone()),
                reason: ActiveValue::Set(recommendation.reason.clone()),
                evidence: ActiveValue::Set(Value::Array(evidence.collect())),
                priority: ActiveValue::Set(priority_of(recommendation).to_owned()),
                status: ActiveValue::Set(OPEN.to_owned()),
                owner: ActiveValue::Set(None),
                external_ref: ActiveValue::Set(None),
                verification_run_id: ActiveValue::Set(None),
                created_at: ActiveValue::Set(at),
                updated_at: ActiveValue::Set(at),
            }
        })
        .collect();
    if rows.is_empty() {
        return Ok(());
    }
    let once = OnConflict::columns([Column::WorkspaceId, Column::RunId, Column::Ordinal])
        .do_nothing()
        .to_owned();
    Entity::insert_many(rows)
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// Work in this state needs a later run that shows it.
const VERIFIED: &str = "verified";
/// The member of a saved capture that says when it was made, not what was captured.
const CAPTURED_AT: &str = "observedAt";

/// A page of the actions of a project: the most urgent first, then the newest.
pub(crate) async fn page(
    txn: &TenantTxn,
    project: Uuid,
    (limit, offset): (u64, u64),
) -> Result<Vec<action::Model>, DbErr> {
    let urgent_first: Expr = Expr::case(Column::Priority.eq("high"), 0)
        .case(Column::Priority.eq("medium"), 1)
        .finally(2)
        .into();
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .order_by(urgent_first, Order::Asc)
        .order_by_desc(Column::CreatedAt)
        .order_by_asc(Column::Ordinal)
        .order_by_asc(Column::Id)
        .limit(limit)
        .offset(offset)
        .all(txn.conn())
        .await
}

/// An action of a project.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: Uuid,
    id: Uuid,
) -> Result<Option<action::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .filter(Column::Id.eq(id))
        .one(txn.conn())
        .await
}

/// What a person decided about an action. A member left out stays as it is, and null clears it.
#[expect(
    clippy::option_option,
    reason = "a member left out stays as it is, and null clears it"
)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) status: Option<&'static str>,
    pub(crate) priority: Option<&'static str>,
    pub(crate) owner: Option<Option<String>>,
    pub(crate) external_ref: Option<Option<String>>,
    pub(crate) verification: Option<Option<Uuid>>,
}

impl Change {
    /// Whether it changes nothing.
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The run that shows the work, once this change is saved.
    pub(crate) fn verification_of(&self, row: &action::Model) -> Option<Uuid> {
        self.verification.unwrap_or(row.verification_run_id)
    }

    /// Whether the action would say it is verified without a run that shows it.
    pub(crate) fn lacks_proof(&self, row: &action::Model) -> bool {
        let status = self.status.unwrap_or(&row.status);
        status == VERIFIED && self.verification_of(row).is_none()
    }
}

/// Saves a change of the action as it was read. Nothing when somebody else changed it meanwhile.
pub(crate) async fn change(
    txn: &TenantTxn,
    row: &action::Model,
    change: Change,
    at: OffsetDateTime,
) -> Result<Option<action::Model>, DbErr> {
    let changed = action::ActiveModel {
        status: change
            .status
            .map_or(NotSet, |status| Set(status.to_owned())),
        priority: change
            .priority
            .map_or(NotSet, |priority| Set(priority.to_owned())),
        owner: change.owner.map_or(NotSet, Set),
        external_ref: change.external_ref.map_or(NotSet, Set),
        verification_run_id: change.verification.map_or(NotSet, Set),
        updated_at: Set(at),
        ..Default::default()
    };
    let saved = Entity::update_many()
        .set(changed)
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(row.project_id))
        .filter(Column::Id.eq(row.id))
        .filter(Column::Status.eq(row.status.clone()))
        .filter(Column::UpdatedAt.eq(row.updated_at))
        .exec(txn.conn())
        .await?;
    if saved.rows_affected == 0 {
        return Ok(None);
    }
    find(txn, row.project_id, row.id).await
}

/// Whether a run can show the work advised by another: a later completed run with the same measurement settings.
pub(crate) fn measures_again(advised: &run::Model, later: &run::Model) -> bool {
    later.status == Status::Completed
        && later.series == advised.series
        && later.id != advised.id
        && later.created_at > advised.created_at
}

/// Whether a later run of saved captures read something new: other content, or the same content captured later. A run
/// without a saved capture always read the site or the supplier again.
pub(crate) fn is_fresh(advised: &run::Model, later: &run::Model, samples: &[String]) -> bool {
    if !samples
        .iter()
        .any(|field| advised.input.get(field).is_some())
    {
        return true;
    }
    let text_of = |run: &run::Model, field: &str| run.input.get(field).map(canonical);
    let mut content = samples.iter().filter(|field| *field != CAPTURED_AT);
    if content.any(|field| text_of(advised, field) != text_of(later, field)) {
        return true;
    }
    let before = match advised.input.get(CAPTURED_AT) {
        Some(written) => captured(written),
        None => Some(advised.created_at),
    };
    let after = later.input.get(CAPTURED_AT).and_then(captured);
    matches!((before, after), (Some(before), Some(after)) if after > before)
}

/// When a saved capture was made: a moment, or a day that starts at midnight UTC.
fn captured(written: &Value) -> Option<OffsetDateTime> {
    let written = written.as_str()?;
    let moment = OffsetDateTime::parse(written, &Rfc3339).ok();
    let day = || Date::parse(written, &Iso8601::DATE).ok();
    moment.or_else(|| day().map(|day| day.midnight().assume_utc()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::Duration;
    use time::macros::datetime;

    use super::*;

    const ADVISED_AT: OffsetDateTime = datetime!(2026-03-01 10:00 UTC);

    fn completed(id: u128, input: Value, created_at: OffsetDateTime) -> run::Model {
        run::Model {
            workspace_id: Uuid::nil(),
            id: Uuid::from_u128(id),
            project_id: Uuid::nil(),
            schedule_id: None,
            provider_id: "page-reader".to_owned(),
            capability: "read-page".to_owned(),
            input,
            series: "series".to_owned(),
            status: Status::Completed,
            error: None,
            observations: json!([]),
            recommendations: json!([]),
            cost: None,
            request_key: None,
            created_at,
            started_at: Some(created_at),
            completed_at: Some(created_at),
            figures: 0,
            answers_order: None,
        }
    }

    fn advised(input: Value) -> run::Model {
        completed(1, input, ADVISED_AT)
    }

    fn later(input: Value) -> run::Model {
        completed(2, input, ADVISED_AT + Duration::days(7))
    }

    #[test]
    fn only_a_later_completed_run_of_the_series_measures_again() {
        let first = advised(json!({}));
        assert!(measures_again(&first, &later(json!({}))));
        assert!(!measures_again(&first, &first));
        assert!(!measures_again(&later(json!({})), &first));
        let mut other = later(json!({}));
        other.series = "another".to_owned();
        assert!(!measures_again(&first, &other));
        let mut waiting = later(json!({}));
        waiting.status = Status::Queued;
        assert!(!measures_again(&first, &waiting));
    }

    #[test]
    fn the_same_saved_capture_shows_nothing_new() {
        let samples = ["html".to_owned(), "observedAt".to_owned()];
        let page = json!({ "url": "https://harbor-cafe.example.com/", "html": "<p>menu</p>" });
        let fresh = |before: &Value, after: &Value| {
            is_fresh(&advised(before.clone()), &later(after.clone()), &samples)
        };
        assert!(!fresh(&page, &page));
        let mut changed = page.clone();
        changed["html"] = json!("<p>menu, open from eight</p>");
        assert!(fresh(&page, &changed));

        let captured = |at: &str| {
            let mut page = page.clone();
            page["observedAt"] = json!(at);
            page
        };
        assert!(fresh(&page, &captured("2026-03-02")));
        assert!(!fresh(&page, &captured("2026-03-01")));
        let before = captured("2026-02-01T08:00:00Z");
        assert!(fresh(&before, &captured("2026-02-01T09:30:00+01:00")));
        assert!(!fresh(&before, &captured("2026-02-01T09:00:00+01:00")));
        assert!(!fresh(&before, &captured("last week")));
        assert!(!fresh(&before, &page));
    }

    #[test]
    fn a_run_without_a_saved_capture_read_the_site_again() {
        let live = json!({ "url": "https://harbor-cafe.example.com/" });
        let samples = ["html".to_owned()];
        assert!(is_fresh(
            &advised(live.clone()),
            &later(live.clone()),
            &samples
        ));
        assert!(is_fresh(&advised(live.clone()), &later(live), &[]));
    }
}
