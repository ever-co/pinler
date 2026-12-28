// SPDX-License-Identifier: Apache-2.0
//! The entries of a project and what happened to them. An entry moves only from the state and the content it was read
//! in, so two changes at once never both apply.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_destination_api::PreparedChange;
use ever_pinler_destinations::handoff::Receipt;
use ever_pinler_http::Paging;
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use sea_orm::{QueryOrder, QuerySelect};
use serde_json::{Map, Value};
use time::OffsetDateTime;

use crate::build::{Built, Draft};
use crate::tables::entry;
use crate::tables::event;
use crate::tables::kinds::State;

/// The events a read entry shows, newest first.
const EVENTS_SHOWN: u64 = 50;

/// An entry of the project, or nothing when the project has none with this id.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<entry::Model>, DbErr> {
    let of_project = entry::Column::ProjectId.eq(project.uuid());
    let query = entry::Entity::find_by_id(id).filter(of_project);
    query.one(txn.conn()).await
}

/// The entries of a project, the latest changed first, in one state when one is asked.
pub(crate) async fn page(
    txn: &TenantTxn,
    project: ProjectId,
    state: Option<State>,
    paging: Paging,
) -> Result<Vec<entry::Model>, DbErr> {
    let mut query = entry::Entity::find().filter(entry::Column::ProjectId.eq(project.uuid()));
    if let Some(state) = state {
        query = query.filter(entry::Column::State.eq(state));
    }
    let ordered = query
        .order_by_desc(entry::Column::UpdatedAt)
        .order_by_desc(entry::Column::Id);
    let paged = ordered.limit(paging.limit()).offset(paging.offset());
    paged.all(txn.conn()).await
}

/// The latest events of an entry, newest first.
pub(crate) async fn events(txn: &TenantTxn, id: Uuid) -> Result<Vec<event::Model>, DbErr> {
    let query = event::Entity::find().filter(event::Column::SubmissionId.eq(id));
    let ordered = query
        .order_by_desc(event::Column::CreatedAt)
        .order_by_desc(event::Column::Id);
    ordered.limit(EVENTS_SHOWN).all(txn.conn()).await
}

/// The prepared change, as it was stored whole.
pub(crate) fn change_of(row: &entry::Model) -> Option<PreparedChange> {
    serde_json::from_value(row.change.clone()).ok()
}

/// Where the entry went, once it was sent.
pub(crate) fn receipt_of(row: &entry::Model) -> Option<Receipt> {
    let kind = row.receipt_kind.clone()?;
    let url = row.receipt_url.clone()?;
    let number = row
        .receipt_number
        .and_then(|number| u64::try_from(number).ok());
    Some(Receipt { kind, url, number })
}

/// Writes a receipt into the columns that keep it.
pub(crate) fn write_receipt(change: &mut entry::ActiveModel, receipt: &Receipt) {
    change.receipt_kind = Set(Some(receipt.kind.clone()));
    change.receipt_url = Set(Some(receipt.url.clone()));
    let number = receipt.number.and_then(|number| i64::try_from(number).ok());
    change.receipt_number = Set(number);
}

/// What one step of an entry records.
#[derive(Debug, Clone, Default)]
#[expect(
    clippy::option_option,
    reason = "a page read without a link differs from a page read for none"
)]
pub(crate) struct Happened {
    /// `approved`, `sent`, `withdrawn` and the like.
    pub(crate) kind: &'static str,
    /// The state the entry left, for a step that closes or moves it.
    pub(crate) from: Option<State>,
    /// What the rest of the step read or changed, as the old detail kept it.
    pub(crate) detail: Map<String, Value>,
    /// The other lists the list's file links to, kept in their own column.
    pub(crate) linked_lists: Vec<String>,
    /// Why a check moved the entry, and the address it read, each in its own column.
    pub(crate) reason: Option<String>,
    pub(crate) url: Option<String>,
    /// The link a listing page gives the product, or none, when the page was read for links.
    pub(crate) link: Option<Option<Value>>,
    /// Whether search engines may index the listing page, when it was read.
    pub(crate) indexable: Option<bool>,
}

impl Happened {
    pub(crate) fn new(kind: &'static str) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }

    /// Notes the state the entry left, as `from` in the detail.
    pub(crate) fn from(mut self, state: State) -> Self {
        self.from = Some(state);
        self
    }

    pub(crate) fn with(mut self, key: &str, value: Value) -> Self {
        self.detail.insert(key.to_owned(), value);
        self
    }

    /// Where a check read the entry, and why it moved it.
    pub(crate) fn checked(mut self, reason: Option<String>, url: String) -> Self {
        self.reason = reason;
        self.url = Some(url);
        self
    }

    /// What a listing page gave the product.
    #[expect(
        clippy::option_option,
        reason = "a page read without a link differs from a page read for none"
    )]
    pub(crate) fn read(mut self, link: Option<Option<Value>>, indexable: Option<bool>) -> Self {
        self.link = link;
        self.indexable = indexable;
        self
    }

    /// What preparing read: the detail of the build, and the lists the list links to.
    pub(crate) fn built(mut self, built: &Built) -> Self {
        self.detail.extend(built.detail());
        self.linked_lists.clone_from(&built.linked_lists);
        self
    }
}

/// Moves the entry from the state and content it was read in, and records the step. Nothing when it changed meanwhile.
pub(crate) async fn moved(
    txn: &TenantTxn,
    row: &entry::Model,
    mut change: entry::ActiveModel,
    happened: Happened,
    event_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<entry::Model>, DbErr> {
    change.updated_at = Set(now);
    let update = entry::Entity::update_many().set(change);
    let this_one = update.filter(entry::Column::Id.eq(row.id));
    let same_state = this_one.filter(entry::Column::State.eq(row.state));
    let unchanged = same_state.filter(entry::Column::ContentHash.eq(row.content_hash.clone()));
    let saved = unchanged.exec(txn.conn()).await?;
    if saved.rows_affected == 0 {
        return Ok(None);
    }
    let found = entry::Entity::find_by_id(row.id).one(txn.conn()).await?;
    let Some(found) = found else {
        return Ok(None);
    };
    record(txn, &found, happened, event_id, now).await?;
    Ok(Some(found))
}

/// Records a step of the entry in the state it is in now.
pub(crate) async fn record(
    txn: &TenantTxn,
    row: &entry::Model,
    happened: Happened,
    event_id: Uuid,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let Happened {
        kind,
        from,
        detail,
        linked_lists,
        reason,
        url,
        link,
        indexable,
    } = happened;
    let link_read = link.is_some();
    let linked_lists = (!linked_lists.is_empty()).then_some(linked_lists);
    let event = event::ActiveModel {
        id: Set(event_id),
        workspace_id: Set(row.workspace_id),
        project_id: Set(row.project_id),
        submission_id: Set(row.id),
        kind: Set(kind.to_owned()),
        state: Set(row.state),
        from_state: Set(from),
        reason: Set(reason),
        url: Set(url),
        link: Set(link.flatten()),
        link_read: Set(link_read),
        indexable: Set(indexable),
        linked_lists: Set(linked_lists),
        detail: Set(Value::Object(detail)),
        created_at: Set(now),
    };
    event::Entity::insert(event)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// The detail of an event as the old one read: the members kept in their own columns go back in.
pub(crate) fn detail_of(event: &event::Model) -> Value {
    let mut detail = match &event.detail {
        Value::Object(members) => members.clone(),
        _ => Map::new(),
    };
    if let Some(from) = event.from_state {
        detail.insert("from".to_owned(), Value::String(from.word()));
    }
    if let Some(reason) = &event.reason {
        detail.insert("reason".to_owned(), Value::String(reason.clone()));
    }
    if let Some(url) = &event.url {
        detail.insert("url".to_owned(), Value::String(url.clone()));
    }
    if event.link_read {
        let link = event.link.clone().unwrap_or(Value::Null);
        detail.insert("link".to_owned(), link);
    }
    if let Some(indexable) = event.indexable {
        detail.insert("indexable".to_owned(), Value::Bool(indexable));
    }
    if let Some(lists) = &event.linked_lists {
        let lists = lists.iter().cloned().map(Value::String).collect();
        detail.insert("linkedLists".to_owned(), Value::Array(lists));
    }
    Value::Object(detail)
}

/// The entry a request key of the project made, when there is one.
pub(crate) async fn by_request_key(
    txn: &TenantTxn,
    project: ProjectId,
    key: &str,
) -> Result<Option<entry::Model>, DbErr> {
    let of_project = entry::Entity::find().filter(entry::Column::ProjectId.eq(project.uuid()));
    let with_key = of_project.filter(entry::Column::RequestKey.eq(key));
    with_key.one(txn.conn()).await
}

/// A prepared entry about to be added.
pub(crate) struct NewEntry<'a> {
    pub(crate) id: Uuid,
    pub(crate) project: ProjectId,
    pub(crate) destination: &'a str,
    pub(crate) destination_revision: u32,
    pub(crate) profile_revision: u32,
    pub(crate) draft: &'a Draft,
    pub(crate) built: &'a Built,
    pub(crate) request_key: Option<String>,
}

fn revision(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// The columns a build writes.
fn built_columns(row: &mut entry::ActiveModel, built: &Built) -> Result<(), DbErr> {
    let prepared = &built.prepared;
    let change =
        serde_json::to_value(&prepared.change).map_err(|error| DbErr::Json(error.to_string()))?;
    let problems =
        serde_json::to_value(&prepared.problems).map_err(|error| DbErr::Json(error.to_string()))?;
    row.change = Set(change);
    row.content_hash = Set(prepared.hash.clone());
    row.problems = Set(problems);
    let headings = prepared
        .sections
        .iter()
        .map(|section| section.heading.clone());
    row.sections = Set(headings.collect());
    Ok(())
}

/// Adds a prepared entry as a draft with its first event. Nothing when the project has an open entry for the
/// destination already, or another entry with the request key.
pub(crate) async fn add(
    txn: &TenantTxn,
    new: NewEntry<'_>,
    event_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<entry::Model>, DbErr> {
    let mut row = entry::ActiveModel {
        id: Set(new.id),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(new.project.uuid()),
        destination_id: Set(new.destination.to_owned()),
        destination_revision: Set(revision(new.destination_revision)),
        profile_revision: Set(revision(new.profile_revision)),
        state: Set(State::Draft),
        route: Set(None),
        section: Set(new.draft.section.clone()),
        entry_override: Set(new.draft.entry.clone()),
        description_override: Set(new.draft.description.clone()),
        plan: Set(None),
        request_key: Set(new.request_key),
        approved_hash: Set(None),
        approved_at: Set(None),
        receipt_kind: Set(None),
        receipt_url: Set(None),
        receipt_number: Set(None),
        error: Set(None),
        last_checked_at: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    };
    built_columns(&mut row, new.built)?;
    let insert = entry::Entity::insert(row).on_conflict(OnConflict::new().do_nothing().to_owned());
    let added = insert.exec_without_returning(txn.conn()).await?;
    if added == 0 {
        return Ok(None);
    }
    let found = entry::Entity::find_by_id(new.id).one(txn.conn()).await?;
    let Some(found) = found else {
        return Ok(None);
    };
    let happened = Happened::new("prepared").built(new.built);
    record(txn, &found, happened, event_id, now).await?;
    Ok(Some(found))
}

/// Writes a new build of an entry. A changed entry, or one with a problem, goes back to draft and loses its approval,
/// which named the content as it was. Nothing when the entry moved meanwhile.
pub(crate) async fn rebuilt(
    txn: &TenantTxn,
    row: &entry::Model,
    rebuild: Rebuild<'_>,
    event_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<entry::Model>, DbErr> {
    let Rebuild {
        kind,
        draft,
        built,
        destination_revision,
        profile_revision,
        error,
    } = rebuild;
    let changed = built.prepared.hash != row.content_hash;
    let reopened = changed || !built.prepared.problems.is_empty();
    let state = if reopened { State::Draft } else { row.state };
    let mut change = entry::ActiveModel {
        section: Set(draft.section.clone()),
        entry_override: Set(draft.entry.clone()),
        description_override: Set(draft.description.clone()),
        destination_revision: Set(revision(destination_revision)),
        profile_revision: Set(revision(profile_revision)),
        state: Set(state),
        error: Set(error.map(str::to_owned)),
        updated_at: Set(now),
        ..Default::default()
    };
    if reopened {
        change.approved_hash = Set(None);
        change.approved_at = Set(None);
    }
    built_columns(&mut change, built)?;
    let update = entry::Entity::update_many().set(change);
    let this_one = update.filter(entry::Column::Id.eq(row.id));
    let same_state = this_one.filter(entry::Column::State.eq(row.state));
    let saved = same_state.exec(txn.conn()).await?;
    if saved.rows_affected == 0 {
        return Ok(None);
    }
    let found = entry::Entity::find_by_id(row.id).one(txn.conn()).await?;
    let Some(found) = found else {
        return Ok(None);
    };
    let happened = Happened::new(kind)
        .built(built)
        .with("changed", Value::Bool(changed));
    record(txn, &found, happened, event_id, now).await?;
    Ok(Some(found))
}

/// A new build of an entry, and why it was made.
pub(crate) struct Rebuild<'a> {
    /// `edited`, `refreshed`, or `changed` when a send found the list changed.
    pub(crate) kind: &'static str,
    pub(crate) draft: &'a Draft,
    pub(crate) built: &'a Built,
    pub(crate) destination_revision: u32,
    pub(crate) profile_revision: u32,
    /// What the entry tells a person after it, if anything.
    pub(crate) error: Option<&'a str>,
}
