// SPDX-License-Identifier: Apache-2.0
//! Puts people and companies on the list.

use std::collections::BTreeSet;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::ContactId;
use ever_pinler_delivery_api::{
    AddEntry, AddedEntry, AddressSuppressed, EntryId, EntryReason, Level, ReadFor,
};
use ever_pinler_people_api::{CompanyDomain, WhoIs, person_not_found};
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, ExprTrait as _, Func, OnConflict};
use sea_orm::{Condition, IntoActiveModel as _};
use time::OffsetDateTime;

use super::ask::{is_same_entry, names_of};
use super::marks::{Mark, Marks, Name};
use super::{AT_ONCE, DoNotWrite, Halt, Somebody, is_heard, level_of};
use crate::tables::kinds::{BlockLevel, By, EntryReason as Reason};
use crate::tables::{block, block_mark};

/// What makes two rows the same cause, as the index `delivery_blocks_one_a_cause` has it.
const ONE_A_CAUSE: [block::Column; 8] = [
    block::Column::WorkspaceId,
    block::Column::Mark,
    block::Column::Reason,
    block::Column::Level,
    block::Column::ProjectId,
    block::Column::AudienceId,
    block::Column::Because,
    block::Column::Piece,
];

/// Whom an entry is about, once they were looked up.
#[derive(Debug, Clone)]
pub(crate) enum About {
    Somebody(Somebody),
    Company(CompanyDomain),
}

/// What came of one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Added {
    /// The list did not have it.
    pub(super) is_new: bool,
    /// The entry, when the project that noted it caused it first.
    pub(super) entry: Option<EntryId>,
}

/// What is about to be noted.
#[derive(Debug, Clone)]
pub(super) struct Noted {
    pub(super) about: About,
    pub(super) project: ProjectId,
    pub(super) level: Level,
    pub(super) reason: EntryReason,
    pub(super) happened_at: Option<OffsetDateTime>,
    pub(super) because: Option<String>,
    pub(super) piece: Option<String>,
    pub(super) origin: Option<String>,
    pub(super) note: Option<String>,
    pub(super) by: Actor,
}

/// A row that is about to be written.
struct Draft {
    row: block::Model,
    /// Every mark it will be found by.
    marks: BTreeSet<Mark>,
    /// The marks an entry about the same address may have already.
    before: Vec<Mark>,
}

impl About {
    /// How whoever an entry names is looked up. Nothing for a company.
    pub(crate) fn who(read: &ReadFor) -> Option<WhoIs> {
        match read {
            ReadFor::Contact(id) => Some(WhoIs::Contact(*id)),
            ReadFor::Address(address) => Some(WhoIs::Address(address.clone())),
            ReadFor::Company(_) => None,
        }
    }

    /// Whom it is about. An id that leads to nobody of this project is refused.
    pub(crate) fn of(read: ReadFor, somebody: Somebody) -> Result<Self, Halt> {
        match read {
            ReadFor::Company(domain) => Ok(Self::Company(domain)),
            ReadFor::Contact(_) if somebody.known.contact.is_none() => {
                Err(person_not_found().into())
            }
            ReadFor::Contact(_) | ReadFor::Address(_) => Ok(Self::Somebody(somebody)),
        }
    }

    const fn contact(&self) -> Option<ContactId> {
        match self {
            Self::Somebody(somebody) => somebody.known.contact,
            Self::Company(_) => None,
        }
    }

    /// What it is found by, the first one before all others. A "no" of a person holds for every address and every id they
    /// have. A dead address is no more than an address, and so is one that somebody typed.
    fn names(&self, reason: EntryReason) -> Vec<Name<'_>> {
        let somebody = match self {
            Self::Company(domain) => return vec![Name::Company(domain.as_str())],
            Self::Somebody(somebody) => somebody,
        };
        if let Some(WhoIs::Address(address)) = &somebody.who {
            return vec![Name::Address(address)];
        }
        let mut names = names_of(&somebody.known);
        if reason.is_of_the_address() {
            names.truncate(1);
        }
        names
    }
}

/// Whether two rows would be the same cause of the same entry. The table keeps one of them.
fn is_same_cause(one: &block::Model, other: &block::Model) -> bool {
    let of = |row: &block::Model| (row.project_id, row.because.clone(), row.piece.clone());
    is_same_entry(one, other) && of(one) == of(other)
}

impl DoNotWrite<'_> {
    /// Notes one entry.
    pub(crate) async fn add(&self, about: About, asked: AddEntry) -> Result<AddedEntry, Halt> {
        let noted = Noted {
            about,
            project: asked.project,
            level: asked.level,
            reason: asked.reason,
            happened_at: Some(asked.at),
            because: asked.because.map(|record| record.to_string()),
            piece: None,
            origin: None,
            note: asked.note,
            by: asked.actor,
        };
        let marks = Marks::of(self.cx, self.txn).await?;
        let added = self.note(&marks, &[noted]).await?;
        let (is_new, entry) = added
            .first()
            .map_or((false, None), |one| (one.is_new, one.entry));
        Ok(AddedEntry {
            is_new,
            entry,
            // No message waits here yet.
            stopped: 0,
        })
    }

    /// Notes these, and says of each what came of it. Two of them that say the same are one entry.
    pub(super) async fn note(&self, marks: &Marks, noted: &[Noted]) -> Result<Vec<Added>, Halt> {
        let separate = self.are_separate().await?;
        let mut drafts: Vec<Draft> = Vec::with_capacity(noted.len());
        // Which draft each of them became, and whether it was the first one to become it.
        let mut became = Vec::with_capacity(noted.len());
        for one in noted {
            let draft = self.draft(marks, separate, one);
            let same = |other: &Draft| is_same_cause(&other.row, &draft.row);
            if let Some(place) = drafts.iter().position(same) {
                let last = &mut drafts[place].row.last_said_at;
                *last = Ord::max(*last, draft.row.last_said_at);
                became.push((place, false));
            } else {
                became.push((drafts.len(), true));
                drafts.push(draft);
            }
        }
        let before = self.noted_before(&drafts).await?;
        let kept = self.keep(&drafts).await?;
        self.tell(&drafts, &kept).await?;
        let added = became.into_iter().map(|(place, is_first)| {
            let (draft, row) = (&drafts[place], &kept[place]);
            let same = before
                .iter()
                .filter(|other| draft.is_said_by(other, separate));
            let mut same: Vec<&block::Model> = same.collect();
            let is_new = is_first && same.is_empty();
            same.push(row);
            let first = same.into_iter().min_by_key(|row| (row.noted_at, row.id));
            let first = first.filter(|first| first.project_id == row.project_id);
            Added {
                is_new,
                entry: first.map(|first| EntryId(first.id)),
            }
        });
        Ok(added.collect())
    }

    /// What the list has about the same addresses and domains.
    async fn noted_before(&self, drafts: &[Draft]) -> Result<Vec<block::Model>, DbErr> {
        let marks: Vec<&Mark> = drafts.iter().flat_map(|draft| &draft.before).collect();
        let mut before = Vec::new();
        for some in marks.chunks(AT_ONCE) {
            let some = some.iter().map(|mark| (*mark).clone());
            let rows = block::Entity::find()
                .filter(self.that_hold().add(block::Column::Mark.is_in(some)))
                .all(self.txn.conn());
            before.extend(rows.await?);
        }
        Ok(before)
    }

    /// Writes the drafts and gives the row each of them has now. A cause that was noted before keeps its row.
    async fn keep(&self, drafts: &[Draft]) -> Result<Vec<block::Model>, DbErr> {
        use block::Column as C;
        if drafts.is_empty() {
            return Ok(Vec::new());
        }
        let before = Expr::col((block::Entity, C::LastSaidAt));
        let now = Expr::col((Alias::new("excluded"), C::LastSaidAt));
        let last = Func::greatest([before, now]);
        let said_again = OnConflict::columns(ONE_A_CAUSE)
            .target_and_where(Expr::col(C::LiftedAt).is_null())
            .value(C::LastSaidAt, last)
            .to_owned();
        let rows = drafts.iter().map(|draft| draft.row.clone());
        let written = block::Entity::insert_many(rows.map(all_of))
            .on_conflict(said_again)
            .exec_with_returning(self.txn.conn())
            .await?;
        let mut kept = Vec::with_capacity(drafts.len());
        for draft in drafts {
            let own = written.iter().find(|row| is_same_cause(row, &draft.row));
            let own = own.ok_or_else(|| DbErr::RecordNotInserted)?;
            kept.push(own.clone());
        }
        self.keep_marks(drafts, &kept).await?;
        self.forget_the_erased(drafts).await?;
        Ok(kept)
    }

    async fn keep_marks(&self, drafts: &[Draft], kept: &[block::Model]) -> Result<(), DbErr> {
        let marks = drafts.iter().zip(kept).flat_map(|(draft, row)| {
            draft.marks.iter().map(|mark| block_mark::ActiveModel {
                workspace_id: Set(row.workspace_id),
                mark: Set(mark.clone()),
                block_id: Set(row.id),
            })
        });
        let marks: Vec<block_mark::ActiveModel> = marks.collect();
        for some in marks.chunks(AT_ONCE) {
            let once = OnConflict::new().do_nothing().to_owned();
            block_mark::Entity::insert_many(some.iter().cloned())
                .on_conflict(once)
                .exec_without_returning(self.txn.conn())
                .await?;
        }
        Ok(())
    }

    /// Whoever is erased has no words left on the list, also in the entries from before.
    async fn forget_the_erased(&self, drafts: &[Draft]) -> Result<(), DbErr> {
        let erased = drafts
            .iter()
            .filter(|draft| draft.row.reason == Reason::Erased);
        let marks: Vec<Mark> = erased
            .flat_map(|draft| draft.marks.iter().cloned())
            .collect();
        for some in marks.chunks(AT_ONCE) {
            let found_by = block_mark::Column::Mark.is_in(some.iter().cloned());
            let theirs = block::Column::Id.in_subquery(self.entries_with(found_by));
            self.empty(Condition::all().add(theirs)).await?;
        }
        Ok(())
    }

    /// Says of each cause that was written, and was not there yet, that somebody came on the list.
    async fn tell(&self, drafts: &[Draft], kept: &[block::Model]) -> Result<(), DbErr> {
        let written = drafts.iter().zip(kept);
        for (_, row) in written.filter(|(draft, row)| draft.row.id == row.id) {
            let event = AddressSuppressed {
                entry_id: EntryId(row.id),
                project_id: ProjectId(row.project_id),
                contact_id: row.contact_id.map(ContactId),
                level: level_of(row),
                reason: row.reason.into(),
            };
            self.cx.events().emit(self.txn, &event).await?;
        }
        Ok(())
    }

    fn draft(&self, marks: &Marks, separate: bool, noted: &Noted) -> Draft {
        let names = noted.about.names(noted.reason);
        let is_erased = noted.reason == EntryReason::Erased;
        let mut shown = names.iter().filter_map(Name::shown).filter(|_| !is_erased);
        let (level, audience) = match noted.level {
            Level::Workspace => (BlockLevel::Workspace, None),
            Level::Project => (BlockLevel::Project, None),
            Level::Audience(audience) => (BlockLevel::Audience, Some(audience.uuid())),
        };
        let now = self.cx.now();
        let contact = noted.about.contact().filter(|_| !is_erased);
        let row = block::Model {
            workspace_id: self.txn.scope().workspace().uuid(),
            id: self.cx.ids().next(),
            project_id: noted.project.uuid(),
            level,
            audience_id: audience,
            reason: noted.reason.into(),
            only_here: separate
                && level == BlockLevel::Workspace
                && noted.reason.is_of_one_client(),
            company: matches!(noted.about, About::Company(_)),
            mark: names.first().map_or_default(|name| marks.own(name)),
            shown: shown.next(),
            others: shown.collect(),
            contact_id: contact.map(ContactId::uuid),
            happened_at: noted.happened_at,
            last_said_at: noted.happened_at.unwrap_or(now),
            because: noted.because.clone(),
            piece: noted.piece.clone(),
            origin: noted.origin.clone(),
            note: noted.note.clone().filter(|_| !is_erased),
            noted_by: By(noted.by.clone()),
            noted_at: now,
            lifted_at: None,
            lifted_as: None,
            lifted_by: None,
            lifted_why: None,
            consent_id: None,
        };
        Draft {
            row,
            marks: names.iter().map(|name| marks.own(name)).collect(),
            before: names.first().map_or_default(|name| marks.every(name)),
        }
    }
}

impl Draft {
    /// Whether a row says the same and is heard where this one was said.
    fn is_said_by(&self, row: &block::Model, separate: bool) -> bool {
        let of = |row: &block::Model| (row.level, row.audience_id, row.reason);
        let is_the_same = of(row) == of(&self.row) && self.before.contains(&row.mark);
        is_the_same && is_heard(row, self.row.project_id, separate)
    }
}

fn all_of(row: block::Model) -> block::ActiveModel {
    row.into_active_model().reset_all()
}
