// SPDX-License-Identifier: Apache-2.0
//! An entry of the list as a request gets it.

use ever_pinler_core::actor::Actor;
use ever_pinler_delivery_api::{BlockReason, COMPANY_SENTENCE, EntryReason};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::names::{LevelName, LiftedAsName, LiftsName, ReasonName, SourceName};
use super::writers::{WriterView, Writers};
use crate::blocks::{Entry, Page, level_of};
use crate::tables::block;

/// Why and how somebody stands on the list. An entry holds for as long as one of its causes does.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DoNotWriteCause)]
pub(crate) struct CauseView {
    /// What an owner names to lift this one.
    id: Uuid,
    /// The project it came to.
    project_id: Uuid,
    source: SourceName,
    /// The record that caused it, such as a mail.
    #[schema(required = true)]
    record: Option<String>,
    /// Where the list with it came from.
    #[schema(required = true)]
    origin: Option<String>,
    /// What somebody wrote beside it.
    #[schema(required = true)]
    note: Option<String>,
    /// When it happened. Null when a list from elsewhere did not say.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    happened_at: Option<OffsetDateTime>,
    noted_by: WriterView,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    noted_at: OffsetDateTime,
    /// How it was taken back. Null while it holds.
    #[schema(required = true)]
    lifted: Option<LiftedView>,
}

/// How an entry was taken back.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DoNotWriteLift)]
pub(crate) struct LiftedView {
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    at: OffsetDateTime,
    how: LiftedAsName,
    /// Who did it. Null when the person signed up again themselves.
    #[schema(required = true)]
    by: Option<WriterView>,
    /// The reason of an owner.
    #[schema(required = true)]
    why: Option<String>,
}

/// Somebody nobody writes to, or a company.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DoNotWriteEntry)]
pub(crate) struct EntryView {
    /// The newest cause of it. Null for an entry another project of the workspace noted.
    #[schema(required = true)]
    id: Option<Uuid>,
    /// The address or the domain. Null once the person was erased.
    #[schema(required = true)]
    address: Option<String>,
    /// The other addresses the person had when it was noted. It holds for each of them.
    other_addresses: Vec<String>,
    /// Whether it is about everybody at this domain and below it.
    company: bool,
    /// The person, when the project knew them.
    #[schema(required = true)]
    person_id: Option<Uuid>,
    level: LevelName,
    /// The audience they left.
    #[schema(required = true)]
    audience_id: Option<Uuid>,
    reason: ReasonName,
    /// The reason in words.
    sentence: String,
    /// Who can take it back.
    lifted_by: LiftsName,
    /// Whether it holds for one project alone, because the projects of the workspace are separate clients.
    only_this_project: bool,
    /// The causes this project noted, or all of them for an owner who asked for every project. The newest comes first. There
    /// are none for an entry another project noted.
    causes: Vec<CauseView>,
}

/// A page of the list.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DoNotWritePage)]
pub(crate) struct PageView {
    pub(super) entries: Vec<EntryView>,
    /// What to give as `after` for the page behind this one. Null when there is none. A page can be short and still have
    /// one behind it.
    #[schema(required = true)]
    pub(super) next: Option<String>,
}

const fn source_of(row: &block::Model) -> SourceName {
    if row.because.is_some() {
        return SourceName::Record;
    }
    if row.piece.is_some() {
        return SourceName::List;
    }
    SourceName::Hand
}

fn sentence(reason: EntryReason, company: bool) -> String {
    let sentence = if company {
        COMPANY_SENTENCE
    } else {
        BlockReason::from(reason).sentence()
    };
    sentence.to_owned()
}

impl CauseView {
    pub(super) fn of(row: block::Model, writers: &Writers) -> Self {
        let source = source_of(&row);
        let lifted = row.lifted_at.zip(row.lifted_as);
        let lifted = lifted.map(|(at, how)| LiftedView {
            at,
            how: how.into(),
            by: row.lifted_by.as_ref().map(|by| writers.view(&by.0)),
            why: row.lifted_why,
        });
        Self {
            id: row.id,
            project_id: row.project_id,
            source,
            record: row.because,
            origin: row.origin,
            note: row.note,
            happened_at: row.happened_at,
            noted_by: writers.view(&row.noted_by.0),
            noted_at: row.noted_at,
            lifted,
        }
    }
}

impl EntryView {
    /// The line of one cause, with these causes behind it.
    pub(super) fn own(row: block::Model, causes: Vec<block::Model>, writers: &Writers) -> Self {
        let (level, audience_id) = LevelName::of(level_of(&row));
        let reason = EntryReason::from(row.reason);
        let causes = causes
            .into_iter()
            .map(|cause| CauseView::of(cause, writers));
        Self {
            id: Some(row.id),
            address: row.shown,
            other_addresses: row.others,
            company: row.company,
            person_id: row.contact_id,
            level,
            audience_id,
            reason: reason.into(),
            sentence: sentence(reason, row.company),
            lifted_by: reason.lifted_by().into(),
            only_this_project: row.only_here,
            causes: causes.collect(),
        }
    }

    fn of(entry: Entry, writers: &Writers) -> Self {
        match entry {
            Entry::Own { newest, causes } => Self::own(*newest, causes, writers),
            Entry::Elsewhere { address, reason } => {
                let reason = EntryReason::from(reason);
                Self {
                    id: None,
                    address: Some(address.as_str().to_owned()),
                    other_addresses: Vec::new(),
                    company: false,
                    person_id: None,
                    level: LevelName::Workspace,
                    audience_id: None,
                    reason: reason.into(),
                    sentence: sentence(reason, false),
                    lifted_by: reason.lifted_by().into(),
                    only_this_project: false,
                    causes: Vec::new(),
                }
            }
        }
    }
}

/// Everybody a page names, so that their names are asked for once.
pub(super) fn actors(page: &Page) -> impl Iterator<Item = &Actor> {
    let causes = page.entries.iter().flat_map(|entry| match entry {
        Entry::Own { causes, .. } => causes.as_slice(),
        Entry::Elsewhere { .. } => &[],
    });
    causes.flat_map(who_acted)
}

/// Who noted a cause, and who took it back.
pub(super) fn who_acted(row: &block::Model) -> impl Iterator<Item = &Actor> {
    let lifted = row.lifted_by.iter().map(|by| &by.0);
    std::iter::once(&row.noted_by.0).chain(lifted)
}

impl PageView {
    pub(super) fn of(page: Page, writers: &Writers) -> Self {
        let next = page.next.map(|next| next.text());
        let entries = page.entries.into_iter();
        Self {
            entries: entries.map(|entry| EntryView::of(entry, writers)).collect(),
            next,
        }
    }
}
