// SPDX-License-Identifier: Apache-2.0
//! Takes entries back. An owner takes back what an owner may, one by one. What a person said themselves only they take
//! back, by signing up again, and what the law or an erase put there stays.

use std::collections::BTreeSet;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::record::RecordRef;
use ever_pinler_delivery_api::{
    AddressLifted, EntryId, EntryReason, LiftEntry, LiftedBy, LiftedEntry, OwnerInPerson,
    SignedUpAgain, check_why, entry_not_found, never_lifted, only_an_owner_lifts, person_lifts,
};
use ever_pinler_people_api::person_not_found;
use ever_pinler_projects_api::ProjectId;
use sea_orm::Condition;
use sea_orm::entity::prelude::*;

use super::ask::is_same_entry;
use super::marks::Marks;
use super::{Audiences, DoNotWrite, Halt, Place, Somebody, is_heard, level_of, lifted};
use crate::tables::block;
use crate::tables::kinds::{By, LiftedAs};

/// Who takes something back, and how.
struct Lifting {
    kind: LiftedAs,
    /// Nothing when the person did it themselves.
    by: Option<Actor>,
    /// The reason of an owner.
    why: Option<String>,
    /// The event of a consent.
    consent: Option<Uuid>,
}

fn is_of_the_person(row: &block::Model) -> bool {
    EntryReason::from(row.reason).lifted_by() == LiftedBy::ThePerson
}

impl DoNotWrite<'_> {
    pub(crate) async fn lift(&self, asked: LiftEntry) -> Result<Option<LiftedEntry>, Halt> {
        match asked {
            LiftEntry::ByOwner { entry, why, owner } => self.owner_lifts(entry, &why, &owner).await,
            LiftEntry::SortedWrongly {
                project,
                message,
                actor,
            } => self.sorted_wrongly(project, &message, actor).await,
        }
    }

    /// Takes back one cause. While another one is left the entry still holds.
    async fn owner_lifts(
        &self,
        entry: EntryId,
        why: &str,
        owner: &OwnerInPerson,
    ) -> Result<Option<LiftedEntry>, Halt> {
        let this = block::Column::Id.eq(entry.uuid());
        let row = block::Entity::find()
            .filter(self.of_this_workspace().add(this.clone()))
            .one(self.txn.conn())
            .await?;
        let row = row.ok_or_else(entry_not_found)?;
        match EntryReason::from(row.reason).lifted_by() {
            LiftedBy::Nobody => return Err(never_lifted().into()),
            LiftedBy::ThePerson => return Err(person_lifts().into()),
            LiftedBy::Owner => check_why(why)?,
        }
        let by = Lifting {
            kind: LiftedAs::Owner,
            by: Some(owner.actor().clone()),
            why: Some(why.trim().to_owned()),
            consent: None,
        };
        let rows = self.take_back(Condition::all().add(this), by).await?;
        self.what_ended(&rows).await
    }

    /// Takes back what the sorting of one answer brought about, and nothing the person did themselves.
    async fn sorted_wrongly(
        &self,
        project: ProjectId,
        message: &RecordRef,
        actor: Actor,
    ) -> Result<Option<LiftedEntry>, Halt> {
        use block::Column as C;
        if !actor.is_in_person() {
            return Err(only_an_owner_lifts().into());
        }
        let made = Condition::all()
            .add(C::ProjectId.eq(project.uuid()))
            .add(C::Because.eq(message.to_string()));
        let rows = block::Entity::find()
            .filter(self.that_hold().add(made))
            .all(self.txn.conn())
            .await?;
        let own = rows.iter().filter(|row| is_of_the_person(row));
        let own = C::Id.is_in(own.map(|row| row.id));
        let by = Lifting {
            kind: LiftedAs::SortedWrongly,
            by: Some(actor),
            why: None,
            consent: None,
        };
        let rows = self.take_back(Condition::all().add(own), by).await?;
        self.what_ended(&rows).await
    }

    /// Takes back what somebody said before they confirmed that they want mail again.
    pub(crate) async fn signed_up_again(
        &self,
        somebody: &Somebody,
        word: &SignedUpAgain,
    ) -> Result<Vec<LiftedEntry>, Halt> {
        use block::Column as C;
        if somebody.known.contact.is_none() {
            return Err(person_not_found().into());
        }
        let Some(marks) = Marks::find(self.cx, self.txn).await? else {
            return Ok(Vec::new());
        };
        let place = Place {
            project: word.project,
            audiences: Audiences::One(word.audience),
        };
        let marks: BTreeSet<_> = somebody.marks(&marks).into_iter().collect();
        let found = self.found_by(place, marks).await?;
        let theirs = found.into_values().flatten().filter(is_of_the_person);
        let theirs: Vec<block::Model> = theirs.collect();
        let before = Condition::all()
            .add(C::Id.is_in(theirs.iter().map(|row| row.id)))
            .add(C::LastSaidAt.lte(word.at));
        let by = Lifting {
            kind: LiftedAs::SignedUpAgain,
            by: None,
            why: None,
            consent: Some(word.consent),
        };
        let gone = self.take_back(before, by).await?;
        let is_gone = |row: &&block::Model| gone.iter().any(|gone| gone.id == row.id);
        let left = theirs.iter().filter(|row| !is_gone(row)).map(lifted);
        let left: BTreeSet<LiftedEntry> = left.collect();
        let gone: BTreeSet<LiftedEntry> = gone.iter().map(lifted).collect();
        Ok(gone.difference(&left).copied().collect())
    }

    /// Lifts the entries that hold and match, and tells of each.
    async fn take_back(
        &self,
        which: Condition,
        lifting: Lifting,
    ) -> Result<Vec<block::Model>, DbErr> {
        use block::Column as C;
        let rows = block::Entity::update_many()
            .col_expr(C::LiftedAt, Expr::value(self.cx.now()))
            .col_expr(C::LiftedAs, Expr::value(lifting.kind))
            .col_expr(C::LiftedBy, Expr::value(lifting.by.map(By)))
            .col_expr(C::LiftedWhy, Expr::value(lifting.why))
            .col_expr(C::ConsentId, Expr::value(lifting.consent))
            .filter(self.that_hold().add(which))
            .exec_with_returning(self.txn.conn())
            .await?;
        for row in &rows {
            let event = AddressLifted {
                entry_id: EntryId(row.id),
                project_id: ProjectId(row.project_id),
                contact_id: row.contact_id.map(ContactId),
                level: level_of(row),
                reason: row.reason.into(),
            };
            self.cx.events().emit(self.txn, &event).await?;
        }
        Ok(rows)
    }

    /// The entry these rows were, once nothing else says the same. Of several the one that went furthest.
    async fn what_ended(&self, rows: &[block::Model]) -> Result<Option<LiftedEntry>, Halt> {
        let marks = rows.iter().map(|row| row.mark.clone());
        let left = block::Entity::find()
            .filter(self.that_hold().add(block::Column::Mark.is_in(marks)))
            .all(self.txn.conn())
            .await?;
        let separate = self.are_separate().await?;
        let says_the_same = |other: &block::Model, row: &block::Model| {
            is_same_entry(other, row) && is_heard(other, row.project_id, separate)
        };
        let is_over = |row: &&block::Model| !left.iter().any(|other| says_the_same(other, row));
        Ok(rows.iter().filter(is_over).map(lifted).min())
    }
}
