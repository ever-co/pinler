// SPDX-License-Identifier: Apache-2.0
//! What people of the project write down about somebody or a company. A note belongs to whoever wrote it, and an owner
//! may change each.

use std::collections::BTreeSet;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::principal::{Principal, Role};
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_db::DbErr;
use ever_pinler_people_api::{CompanyId, ContactId, company_not_found, person_not_found};
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, IntoActiveModel as _, QueryOrder as _, QuerySelect as _};

use super::whole::Whole;
use super::{Halt, People};
use crate::tables::kinds::Subject;
use crate::tables::note::{self, Column as C};
use crate::tables::source::By;

/// How many notes a person or a company has.
const MOST: u64 = 500;

/// The longest note, in characters.
pub(crate) const LENGTH: usize = 5_000;

fn check_note(message: String) -> Halt {
    let path = "text".to_owned();
    let errors = vec![FieldProblem { path, message }];
    Problem::invalid("Check this note.", errors).into()
}

fn note_not_found() -> Halt {
    Problem::not_found("Note was not found.").into()
}

fn not_theirs() -> Halt {
    let sentence = "Only whoever wrote this note changes it, or an owner.";
    Problem::forbidden("not_your_note", sentence).into()
}

/// Whether both are the same person or the same key. Who made a key is not always known.
fn is_same(one: &Actor, other: &Actor) -> bool {
    match (one, other) {
        (Actor::Key { key: one, .. }, Actor::Key { key: other, .. }) => one == other,
        _ => one == other,
    }
}

/// Whether this caller may change a note, among those who may change people.
pub(crate) fn may_change(caller: &Principal, note: &note::Model) -> bool {
    let is_owner = caller.runs_installation() || caller.role() == Some(Role::Owner);
    let who = Actor::of(caller);
    is_owner || who.is_some_and(|who| is_same(&who, &note.written_by.0))
}

/// The text without spaces around it.
fn words(text: &str) -> Result<&str, Halt> {
    let text = text.trim();
    if text.is_empty() {
        return Err(check_note("must hold some words".to_owned()));
    }
    if text.chars().count() > LENGTH {
        let most = "must be at most 5000 characters";
        return Err(check_note(most.to_owned()));
    }
    Ok(text)
}

impl People<'_> {
    fn notes(&self) -> Condition {
        Condition::all()
            .add(C::WorkspaceId.eq(self.workspace()))
            .add(C::ProjectId.eq(self.project.uuid()))
    }

    fn notes_about(&self, subject: Subject, ids: Vec<Uuid>) -> Condition {
        self.notes()
            .add(C::Subject.eq(subject))
            .add(C::SubjectId.is_in(ids))
    }

    /// A page of the notes about these ids, the newest first.
    async fn page_of_notes(
        &self,
        about: Condition,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<note::Model>, DbErr> {
        note::Entity::find()
            .filter(about)
            .order_by_desc(C::WrittenAt)
            .order_by_desc(C::Id)
            .limit(limit)
            .offset(offset)
            .all(self.txn.conn())
            .await
    }

    /// Somebody, or the refusal when the project does not know them.
    pub(crate) async fn one(&self, contact: ContactId) -> Result<Whole, Halt> {
        let found = self.read(&[contact]).await?.into_iter().next();
        let (_, whole) = found.ok_or_else(person_not_found)?;
        Ok(whole)
    }

    /// The notes about somebody under each of their ids, the newest first.
    pub(crate) async fn notes_of(
        &self,
        contact: ContactId,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<note::Model>, Halt> {
        let whole = self.one(contact).await?;
        let about = self.notes_about(Subject::Person, whole.ids());
        Ok(self.page_of_notes(about, limit, offset).await?)
    }

    /// The notes about a company, the newest first.
    pub(crate) async fn notes_of_company(
        &self,
        company: CompanyId,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<note::Model>, Halt> {
        let id = company.uuid();
        if self.companies_by_id(BTreeSet::from([id])).await?.is_empty() {
            return Err(company_not_found().into());
        }
        let about = self.notes_about(Subject::Company, vec![id]);
        Ok(self.page_of_notes(about, limit, offset).await?)
    }

    pub(crate) async fn add_note(
        &self,
        contact: ContactId,
        text: &str,
        by: Actor,
    ) -> Result<note::Model, Halt> {
        let text = words(text)?;
        // Of two at once the second counts the note of the first.
        let held = self.hold(contact).await?;
        let held = held.filter(|row| row.removed_at.is_none());
        let whole = self.whole(&held.ok_or_else(person_not_found)?).await?;
        let about = self.notes_about(Subject::Person, whole.ids());
        if self.count_notes(about).await? >= MOST {
            let message = format!("would give this person more than {MOST} notes");
            return Err(check_note(message));
        }
        let id = whole.person.contact_id;
        Ok(self.write_note(Subject::Person, id, text, by).await?)
    }

    pub(crate) async fn add_note_about_company(
        &self,
        company: CompanyId,
        text: &str,
        by: Actor,
    ) -> Result<note::Model, Halt> {
        let text = words(text)?;
        let id = self.hold_company(company).await?.id;
        let about = self.notes_about(Subject::Company, vec![id]);
        if self.count_notes(about).await? >= MOST {
            let message = format!("would give this company more than {MOST} notes");
            return Err(check_note(message));
        }
        Ok(self.write_note(Subject::Company, id, text, by).await?)
    }

    async fn count_notes(&self, about: Condition) -> Result<u64, DbErr> {
        let notes = note::Entity::find().filter(about);
        notes.count(self.txn.conn()).await
    }

    async fn write_note(
        &self,
        subject: Subject,
        subject_id: Uuid,
        text: &str,
        by: Actor,
    ) -> Result<note::Model, DbErr> {
        let note = note::Model {
            workspace_id: self.workspace(),
            id: self.cx.ids().next(),
            project_id: self.project.uuid(),
            subject,
            subject_id,
            text: text.to_owned(),
            written_by: By(by),
            written_at: self.now(),
            changed_at: None,
        };
        let row = note.clone().into_active_model().reset_all();
        note::Entity::insert(row)
            .exec_without_returning(self.txn.conn())
            .await?;
        Ok(note)
    }

    /// The note this caller may change, held for the rest of the transaction.
    async fn their_note(&self, caller: &Principal, note: Uuid) -> Result<note::Model, Halt> {
        let held = note::Entity::update_many()
            .col_expr(C::Text, Expr::col(C::Text))
            .filter(self.notes().add(C::Id.eq(note)))
            .exec_with_returning(self.txn.conn())
            .await?;
        let note = held.into_iter().next().ok_or_else(note_not_found)?;
        let is_there = match note.subject {
            // A note about somebody who was removed is not there either.
            Subject::Person => !self.read(&[ContactId(note.subject_id)]).await?.is_empty(),
            Subject::Company => true,
        };
        if !is_there {
            return Err(note_not_found());
        }
        if !may_change(caller, &note) {
            return Err(not_theirs());
        }
        Ok(note)
    }

    pub(crate) async fn change_note(
        &self,
        caller: &Principal,
        note: Uuid,
        text: &str,
    ) -> Result<note::Model, Halt> {
        let text = words(text)?;
        let mut note = self.their_note(caller, note).await?;
        if note.text == text {
            return Ok(note);
        }
        text.clone_into(&mut note.text);
        note.changed_at = Some(self.now());
        let row = note.clone().into_active_model().reset_all();
        row.update(self.txn.conn()).await?;
        Ok(note)
    }

    pub(crate) async fn remove_note(&self, caller: &Principal, note: Uuid) -> Result<(), Halt> {
        let note = self.their_note(caller, note).await?;
        let gone: Result<_, DbErr> = note::Entity::delete_many()
            .filter(self.notes().add(C::Id.eq(note.id)))
            .exec(self.txn.conn())
            .await;
        gone?;
        Ok(())
    }
}
