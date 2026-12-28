// SPDX-License-Identifier: Apache-2.0
//! The page audits of a project. The page text a person gave an audit stays in the run: a header only says that there
//! was one.

use std::collections::HashMap;

use ever_pinler_core::contract::Answer;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_research_data_api::{
    AuditDays, AuditEvidence, AuditEvidenceAsked, AuditHeader, AuditHeadersAsked, AuditPage,
    AuditPageAsked, AuditScope, ProjectId, RunId,
};
use sea_orm::sea_query::extension::postgres::PgExpr as _;
use sea_orm::sea_query::{Expr, Func};
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _, QuerySelect as _, Select,
};
use serde_json::Value;
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

use super::runs;
use crate::figures::written::text_of;
use crate::service::Done;
use crate::tables::run::{self, Status};

/// The supplier that audits pages.
const PAGE_AUDIT: &str = "page-audit";
/// Its operation.
const AUDIT: &str = "audit";

/// An audit without its findings: what it was asked, value by value, and the type of the page text given to it.
type Row = (
    Uuid,
    OffsetDateTime,
    Option<OffsetDateTime>,
    String,
    Status,
    Option<Value>,
    Option<Value>,
    Option<Value>,
    Option<Value>,
    Option<String>,
);

fn start_of(day: Date) -> OffsetDateTime {
    day.with_time(Time::MIDNIGHT).assume_utc()
}

/// The audits of a project in any state, stored on these days, the newest first.
fn audits(txn: &TenantTxn, project: ProjectId, days: AuditDays) -> Select<run::Entity> {
    use run::Column as R;
    let mut audits = run::Entity::find()
        .filter(R::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(R::ProjectId.eq(project.0))
        .filter(R::ProviderId.eq(PAGE_AUDIT))
        .filter(R::Capability.eq(AUDIT));
    if let Some(from) = days.from {
        audits = audits.filter(R::CreatedAt.gte(start_of(from)));
    }
    if let Some(after) = days.to.and_then(Date::next_day) {
        audits = audits.filter(R::CreatedAt.lt(start_of(after)));
    }
    audits.order_by_desc(R::CreatedAt).order_by_desc(R::Id)
}

async fn headers_of(
    txn: &TenantTxn,
    audits: Select<run::Entity>,
) -> Result<Vec<AuditHeader>, DbErr> {
    use run::Column as R;
    let value = |name: &str| Expr::col(R::Input).get_json_field(name);
    let rows: Vec<Row> = audits
        .select_only()
        .columns([R::Id, R::CreatedAt, R::CompletedAt, R::Series, R::Status])
        .column_as(value("url"), "url")
        .column_as(value("discovery"), "discovery")
        .column_as(value("sitemapUrl"), "sitemap_url")
        .column_as(value("maxPages"), "page_limit")
        .column_as(
            Expr::from(Func::cust("jsonb_typeof").arg(value("html"))),
            "html",
        )
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().map(header).collect())
}

fn header(row: Row) -> AuditHeader {
    let (id, created_at, completed_at, series, status, url, discovery, sitemap, limit, html) = row;
    let is_text = |value: &Option<Value>| value.as_ref().is_none_or(Value::is_string);
    let is_limit = |value: &Value| value.is_string() || value.is_number();
    let valid_types = is_text(&url)
        && is_text(&discovery)
        && is_text(&sitemap)
        && limit.as_ref().is_none_or(is_limit)
        && html.as_deref().is_none_or(|html| html == "string");
    let written = |value: &Option<Value>| text_of(value.as_ref()).map(std::borrow::Cow::into_owned);
    AuditHeader {
        run: RunId(id),
        created_at,
        completed_at,
        series,
        status: runs::status_of(status),
        scope: AuditScope {
            snapshot: html.as_deref() == Some("string"),
            start: written(&url),
            discovery: written(&discovery),
            sitemap_url: written(&sitemap),
            page_limit: written(&limit),
        },
        valid_types,
    }
}

/// The headers of the audits, of one series or of all.
pub(super) async fn headers(
    txn: &TenantTxn,
    asked: &AuditHeadersAsked,
) -> Result<Vec<AuditHeader>, DbErr> {
    let mut audits = audits(txn, asked.project, asked.days);
    if let Some(series) = asked.series.as_deref() {
        audits = audits.filter(run::Column::Series.eq(series));
    }
    headers_of(txn, audits).await
}

/// A page of audits with their findings. One more than asked tells whether others follow.
pub(super) async fn page(txn: &TenantTxn, asked: &AuditPageAsked) -> Done<AuditPage> {
    let audits = audits(txn, asked.project, asked.days)
        .offset(u64::from(asked.offset))
        .limit(u64::from(asked.limit) + 1);
    let mut headers = headers_of(txn, audits).await?;
    let limit = usize::try_from(asked.limit).unwrap_or(usize::MAX);
    let has_more = headers.len() > limit;
    headers.truncate(limit);
    let audits = with_findings(txn, headers).await?;
    Ok(AuditPage { audits, has_more })
}

/// The audits among these runs with their findings, the newest first.
pub(super) async fn with_ids(
    txn: &TenantTxn,
    asked: &AuditEvidenceAsked,
) -> Done<Vec<AuditEvidence>> {
    let ids = asked.runs.iter().map(|run| run.0);
    let audits = audits(txn, asked.project, AuditDays::default());
    let headers = headers_of(txn, audits.filter(run::Column::Id.is_in(ids))).await?;
    with_findings(txn, headers).await
}

async fn with_findings(txn: &TenantTxn, headers: Vec<AuditHeader>) -> Done<Vec<AuditEvidence>> {
    use run::Column as R;
    let ids = headers.iter().map(|header| header.run.0);
    let rows: Vec<(Uuid, Value, Value)> = run::Entity::find()
        .select_only()
        .columns([R::Id, R::Observations, R::Recommendations])
        .filter(R::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(R::Id.is_in(ids))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let rows = rows.into_iter();
    let mut findings: HashMap<Uuid, (Value, Value)> = rows
        .map(|(id, observations, recommendations)| (id, (observations, recommendations)))
        .collect();
    let audits = headers.into_iter().filter_map(|header| {
        let id = header.run.0;
        let (observations, recommendations) = findings.remove(&id)?;
        Some(evidence(header, id, observations, recommendations))
    });
    Ok(audits.collect::<Answer<_>>()?)
}

fn evidence(
    header: AuditHeader,
    id: Uuid,
    observations: Value,
    recommendations: Value,
) -> Answer<AuditEvidence> {
    Ok(AuditEvidence {
        header,
        observations: runs::read(id, observations)?,
        recommendations: runs::read(id, recommendations)?,
    })
}
