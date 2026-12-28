// SPDX-License-Identifier: Apache-2.0
//! What the operations answer about sources, connections and imports.

use ever_pinler_site_source_api::{DataKind, Day};
use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::store::connections::DayCounts;
use crate::tables::kinds::{ConnectionState, Data, ImportKind, ImportState};
use crate::tables::setup::connection;
use crate::tables::work::import;

/// Where a person connects an account for a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectLinkView {
    /// A path of the web app.
    pub(crate) address: String,
    /// `sign_in` for the sign-in at the service, `account_form` for the form where a person enters a key.
    pub(crate) kind: String,
}

impl ConnectLinkView {
    /// As a member of a refusal.
    pub(crate) fn json(&self) -> Value {
        serde_json::json!({ "address": self.address, "kind": self.kind })
    }
}

/// The name of a kind of data.
pub(crate) const fn kind_name(kind: DataKind) -> &'static str {
    match kind {
        DataKind::Search => "search",
        DataKind::Visits => "visits",
        DataKind::Index => "index",
    }
}

/// The name of a kind of data an import reads.
pub(crate) const fn data_name(data: Data) -> &'static str {
    match data {
        Data::Search => "search",
        Data::Visits => "visits",
    }
}

const fn state_name(state: ConnectionState) -> &'static str {
    match state {
        ConnectionState::FirstImport => "first_import",
        ConnectionState::Ready => "ready",
        ConnectionState::Refused => "refused",
        ConnectionState::Off => "off",
    }
}

const fn import_kind_name(kind: ImportKind) -> &'static str {
    match kind {
        ImportKind::First => "first",
        ImportKind::Daily => "daily",
        ImportKind::Repair => "repair",
    }
}

const fn import_state_name(state: ImportState) -> &'static str {
    match state {
        ImportState::Waiting => "waiting",
        ImportState::Running => "running",
        ImportState::Done => "done",
        ImportState::Failed => "failed",
    }
}

/// What a property covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScopeView {
    /// `domain`, `prefix` or `site`.
    pub(crate) kind: String,
    /// The domain, the address the pages start with, or the host.
    pub(crate) value: String,
}

/// A source a project reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataConnectionView {
    pub(crate) id: String,
    pub(crate) plugin_id: String,
    /// The account of the source it reads with, when the workspace saved it beside its first one; none for the first.
    pub(crate) account_id: Option<String>,
    /// The property as the source names it.
    pub(crate) property: String,
    pub(crate) property_label: String,
    pub(crate) scope: ScopeView,
    /// The host of the project's site when it was connected: rows of other hosts are dropped.
    pub(crate) site_host: String,
    /// What it reads: `search`, `visits`, `index`.
    pub(crate) gives: Vec<String>,
    /// The search engine of its search rows.
    pub(crate) engine: Option<String>,
    /// `first_import`, `ready`, `refused` or `off`.
    pub(crate) state: String,
    /// Why, for a refused connection.
    pub(crate) reason: Option<String>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) connected_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) updated_at: OffsetDateTime,
}

impl From<&connection::Model> for SiteDataConnectionView {
    fn from(row: &connection::Model) -> Self {
        let offered = [
            ("search", row.gives_search),
            ("visits", row.gives_visits),
            ("index", row.gives_index),
        ];
        let gives = offered.into_iter().filter(|(_, gives)| *gives);
        Self {
            id: row.id.to_string(),
            plugin_id: row.plugin_id.clone(),
            account_id: row.account_id.map(|account| account.to_string()),
            property: row.property.clone(),
            property_label: row.property_label.clone(),
            scope: ScopeView {
                kind: row.scope_kind.clone(),
                value: row.scope_value.clone(),
            },
            site_host: row.site_host.clone(),
            gives: gives.map(|(name, _)| name.to_owned()).collect(),
            engine: row.engine.clone(),
            state: state_name(row.state).to_owned(),
            reason: row.state_reason.clone(),
            connected_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// An import of a range of days.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataImportView {
    pub(crate) id: String,
    /// `first`, `daily` or `repair`.
    pub(crate) kind: String,
    /// `search` or `visits`.
    pub(crate) data: String,
    /// The oldest day, as `YYYY-MM-DD`.
    pub(crate) from: String,
    /// The newest day.
    pub(crate) to: String,
    /// `waiting`, `running`, `done` or `failed`.
    pub(crate) state: String,
    pub(crate) days_done: i32,
    pub(crate) days_total: i32,
    /// Why it stopped, for a failed import.
    pub(crate) reason: Option<String>,
}

impl From<&import::Model> for SiteDataImportView {
    fn from(row: &import::Model) -> Self {
        Self {
            id: row.id.to_string(),
            kind: import_kind_name(row.kind).to_owned(),
            data: data_name(row.data).to_owned(),
            from: Day(row.from_day).to_string(),
            to: Day(row.to_day).to_string(),
            state: import_state_name(row.state).to_owned(),
            days_done: row.days_done,
            days_total: row.days_total,
            reason: row.reason.clone(),
        }
    }
}

/// What a connection read of one kind of data so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataDaysView {
    /// `search` or `visits`.
    pub(crate) data: String,
    /// Days with every row the source gave.
    pub(crate) read: i64,
    /// Days where the source stopped at its row limit, with search totals that are still true, or may not have counted
    /// every visit.
    pub(crate) cut: i64,
    /// Days the source gave nothing for.
    pub(crate) empty: i64,
    /// Days that could not be read; the next import tries them again.
    pub(crate) failed: i64,
    /// The oldest day with rows.
    pub(crate) oldest: Option<String>,
    /// The newest day with rows.
    pub(crate) newest: Option<String>,
    /// The newest import of this data.
    pub(crate) import: Option<SiteDataImportView>,
}

impl SiteDataDaysView {
    pub(crate) fn of(data: Data, counts: &DayCounts, import: Option<&import::Model>) -> Self {
        Self {
            data: data_name(data).to_owned(),
            read: counts.read,
            cut: counts.cut,
            empty: counts.empty,
            failed: counts.failed,
            oldest: counts.oldest.map(|day| day.to_string()),
            newest: counts.newest.map(|day| day.to_string()),
            import: import.map(SiteDataImportView::from),
        }
    }
}
