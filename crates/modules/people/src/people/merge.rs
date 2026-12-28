// SPDX-License-Identifier: Apache-2.0
//! Two rows of a project are one person. Nothing of either is lost: the one who goes keeps their row and their places, and
//! only leads to the one who stays. What the one who stays gets is written down, so that it can be taken back.

use std::collections::BTreeSet;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::name::DeclName;
use ever_pinler_people_api::{
    Contact, ContactId, ContactMerged, MAX_ALSO, MergeContacts, Profile, person_not_found,
    same_person, too_many_ids,
};
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, IntoActiveModel as _};

use super::whole::Whole;
use super::{Halt, People, details};
use crate::facts::Written;
use crate::same::preview::Choice;
use crate::tables::kinds::Subject;
use crate::tables::merge::{self, AddressBefore, Gave, SeenBefore, WorkplaceBefore};
use crate::tables::person;
use crate::tables::source::By;

/// Something the one who stays takes from the one who goes, although they have a value of their own.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Take {
    Address,
    /// What came along with them from a form or a file.
    Note,
    /// The value of a field.
    Field(DeclName),
}

/// Two people who are one, and what somebody decided about it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Join<'a> {
    pub(crate) stays: ContactId,
    pub(crate) goes: ContactId,
    /// What somebody decided about the two. Where nobody was asked, a detail the one who stays has is kept, and the rest
    /// follows the time it was seen.
    pub(crate) choice: Option<&'a Choice>,
    pub(crate) by: &'a Actor,
}

impl People<'_> {
    /// Another part found that two are one. A detail both have stays as the one who stays has it.
    pub(crate) async fn merge(&self, merge: &MergeContacts) -> Result<Contact, Halt> {
        let join = Join {
            stays: merge.stays,
            goes: merge.goes,
            choice: None,
            by: &merge.actor,
        };
        self.join(join).await.map(|(contact, _)| contact)
    }

    /// Makes one person of two, and answers them with the id under which it can be taken back.
    pub(crate) async fn join(&self, join: Join<'_>) -> Result<(Contact, Uuid), Halt> {
        let (stays, goes) = self.hold_both(join.stays, join.goes).await?;
        if stays.person.contact_id == goes.person.contact_id {
            return Err(same_person().into());
        }
        if stays.also.len() + 1 + goes.also.len() > MAX_ALSO {
            return Err(too_many_ids().into());
        }
        let taken = match join.choice {
            Some(choice) => Some(self.taken(&stays, &goes, choice).await?),
            None => None,
        };
        let taken = taken.as_ref();
        let (id, gone) = (stays.person.contact_id, goes.person.contact_id);
        self.lead(gone, id).await?;
        let new_tags = goes.tags.iter().map(|tag| tag.id);
        let new_tags = new_tags.filter(|new| !stays.tags.iter().any(|tag| tag.id == *new));
        let tags: Vec<Uuid> = new_tags.collect();
        let given = tags.iter().map(|tag| (id, *tag));
        self.give_tags(Subject::Person, given.collect()).await?;

        let mut whole = self.whole(&stays.person).await?;
        let mut copies = details::of(&whole.person);
        let written = self.give_facts(id, gone, taken, &mut copies).await?;
        let gets_address = gives_address(&whole.person, &goes.person, taken);
        let from = own_places_of_the_address(&whole);
        if gets_address && whole.person.address.is_some() {
            self.part_sources_from_address(&mut whole).await?;
        }
        let before = whole.person.clone();
        take_in(&mut whole.person, &goes.person, taken, copies);
        if gets_address {
            take_address(&mut whole.person, &goes.person);
        }
        let gave = what_it_gave(&before, &whole.person, tags, written, from);
        let contact = self.store(whole).await?;
        let merged = self.note_merge(id, gone, gave, join.by).await?;
        let event = ContactMerged {
            contact_id: contact.id,
            project_id: self.project,
            merged_id: ContactId(gone),
        };
        self.emit(&event).await?;
        Ok((contact, merged))
    }

    async fn note_merge(
        &self,
        stays: Uuid,
        goes: Uuid,
        gave: Gave,
        by: &Actor,
    ) -> Result<Uuid, Halt> {
        let (id, now) = (self.cx.ids().next(), self.now());
        let project = self.project.uuid();
        let row = merge::Model {
            workspace_id: self.workspace(),
            id,
            project_id: project,
            subject: Subject::Person,
            stays,
            goes,
            gave: Some(gave),
            by: By(by.clone()),
            at: now,
            undone_by: None,
            undone_at: None,
        };
        merge::Entity::insert(row.into_active_model().reset_all())
            .exec_without_returning(self.txn.conn())
            .await?;
        Ok(id)
    }

    /// Takes both, always in the same order, so that two merges of the same people wait for each other.
    async fn hold_both(&self, stays: ContactId, goes: ContactId) -> Result<(Whole, Whole), Halt> {
        let mut found = Vec::new();
        for id in [stays.min(goes), stays.max(goes)] {
            let held = self.hold(id).await?;
            let held = held.filter(|row| row.removed_at.is_none());
            found.push(held.ok_or_else(person_not_found)?);
        }
        if stays > goes {
            found.reverse();
        }
        let [stays, goes] = [found.first(), found.last()].map(|row| row.ok_or(Halt::Overtaken));
        Ok((self.whole(stays?).await?, self.whole(goes?).await?))
    }

    /// From now on this id, and every id that led to it, leads to somebody else.
    async fn lead(&self, gone: Uuid, to: Uuid) -> Result<(), Halt> {
        use person::Column as C;
        let theirs = Condition::any()
            .add(C::ContactId.eq(gone))
            .add(C::MergedInto.eq(gone));
        person::Entity::update_many()
            .col_expr(C::MergedInto, Expr::value(to))
            .col_expr(C::UpdatedAt, Expr::value(self.now()))
            .filter(self.persons().add(theirs))
            .exec(self.txn.conn())
            .await?;
        person::Entity::update_many()
            .col_expr(C::JoinedTo, Expr::value(to))
            .filter(self.persons().add(C::ContactId.eq(gone)))
            .exec(self.txn.conn())
            .await?;
        Ok(())
    }
}

fn takes(chosen: Option<&BTreeSet<Take>>, what: &Take) -> bool {
    chosen.is_some_and(|chosen| chosen.contains(what))
}

/// Whether the one who stays gets the address of the one who goes.
fn gives_address(
    stays: &person::Model,
    goes: &person::Model,
    chosen: Option<&BTreeSet<Take>>,
) -> bool {
    let is_wanted = stays.address.is_none() || takes(chosen, &Take::Address);
    is_wanted && goes.address.is_some() && goes.address != stays.address
}

/// The places noted under their own id that gave the address they have.
fn own_places_of_the_address(whole: &Whole) -> Vec<Uuid> {
    let id = whole.person.contact_id;
    let own = whole.sources.iter().filter(|place| place.subject_id == id);
    own.filter(|place| place.gave_address)
        .map(|place| place.id)
        .collect()
}

/// What the one who stays does not have yet, or is to take, they get from the one who goes. Their details follow from the
/// facts: a field somebody emptied stays empty.
fn take_in(
    stays: &mut person::Model,
    goes: &person::Model,
    chosen: Option<&BTreeSet<Take>>,
    mut copies: Profile,
) {
    // Whose word for the company stays, their company does.
    let takes_company = takes(chosen, &Take::Field(details::COMPANY));
    let takes_theirs = match (&stays.company, &copies.company, &goes.company) {
        (None, Some(_), _) => goes.company_id.is_some(),
        (None, None, Some(_)) => false,
        (Some(_), _, Some(_)) if takes_company => true,
        _ => stays.company_id.is_none(),
    };
    if takes_theirs {
        stays.company_id = goes.company_id;
        stays.company_since = goes.company_since;
    }
    if copies.note.is_none() || (takes(chosen, &Take::Note) && goes.note.is_some()) {
        copies.note.clone_from(&goes.note);
    }
    details::write(stays, copies);
    stays.example &= goes.example;
    stays.created_at = stays.created_at.min(goes.created_at);
    stays.last_heard_at = stays.last_heard_at.max(goes.last_heard_at);
    stays.last_written_at = stays.last_written_at.max(goes.last_written_at);
}

fn take_address(stays: &mut person::Model, goes: &person::Model) {
    stays.address.clone_from(&goes.address);
    stays.address_site.clone_from(&goes.address_site);
    stays.address_state = goes.address_state;
    stays.address_checked_at = goes.address_checked_at;
    stays.told_by = goes.told_by;
}

fn what_it_gave(
    before: &person::Model,
    after: &person::Model,
    tags: Vec<Uuid>,
    written: Written,
    from: Vec<Uuid>,
) -> Gave {
    let workplace = |row: &person::Model| WorkplaceBefore {
        company: row.company_id,
        since: row.company_since,
    };
    let works_elsewhere = workplace(before) != workplace(after);
    let again = written.again.into_iter();
    let again = again.map(|before| SeenBefore {
        fact: before.id,
        source: before.source.0,
        by: before.set_by,
        observed_at: before.observed_at,
        ends_at: before.ends_at,
        written_at: before.written_at,
    });
    Gave {
        tags,
        facts: written.new,
        ended: written.ended,
        emptied: written.emptied,
        again: again.collect(),
        address: AddressBefore::new(
            before.address.clone(),
            before.address_state,
            before.address_checked_at,
            before.told_by,
            from,
        ),
        workplace: works_elsewhere.then(|| workplace(before)),
        note: before.note.clone(),
        created_at: before.created_at,
        last_heard_at: before.last_heard_at,
        last_written_at: before.last_written_at,
        example: before.example,
    }
}
