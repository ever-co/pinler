// SPDX-License-Identifier: Apache-2.0
//! The tags people have.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::actor::Actor;
use ever_pinler_core::problem::FieldProblem;
use ever_pinler_db::DbErr;
use ever_pinler_people_api::{
    ChangeTags, ContactId, ContactPart, ContactUpdated, GivenTags, MAX_TAGS, TagAdded, TagId,
    TagsChanged, check_details, is_same_tag, person_not_found, too_many_tags,
};
use sea_orm::ActiveValue::Set;
use sea_orm::SqlErr;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;

use super::{Halt, People};
use crate::tables::kinds::Subject;
use crate::tables::{person, tag, tagged};

/// How many tags a project has.
pub(super) const MOST_IN_PROJECT: usize = 500;

/// How many rows one statement writes. The database takes no more than 65,535 values at once.
const AT_ONCE: usize = 1_000;

/// The form in which two tags are one.
pub(crate) fn form(name: &str) -> String {
    name.to_lowercase()
}

/// What changes for somebody.
struct Change {
    person: Uuid,
    /// The names of the tags they get.
    gets: Vec<String>,
    loses: bool,
}

impl People<'_> {
    pub(crate) async fn tag(
        &self,
        change: &ChangeTags,
        given: &GivenTags,
    ) -> Result<TagsChanged, Halt> {
        let people = self.hold_everybody(&change.contacts).await?;
        let known = self.tags().await?;
        let had = self.tags_of_everybody(&people).await?;
        let changes = changes(&had, given)?;
        if changes.is_empty() {
            return Ok(TagsChanged { changed: 0 });
        }
        let gets = changes.iter().flat_map(|one| &one.gets);
        let wanted: BTreeMap<String, &String> = gets.map(|name| (form(name), name)).collect();
        let known = self.with_tags(known, &wanted).await?;

        let id_of = |name: &str| {
            let found = known.iter().find(|tag| is_same_tag(&tag.name, name));
            found.map(|tag| tag.id).ok_or(Halt::Overtaken)
        };
        let mut pairs = Vec::new();
        for one in &changes {
            for name in &one.gets {
                pairs.push((one.person, id_of(name)?));
            }
        }
        self.give_tags(Subject::Person, pairs.clone()).await?;
        let losing = changes.iter().filter(|one| one.loses);
        let losing: Vec<Uuid> = losing.map(|one| one.person).collect();
        let is_off = |tag: &&tag::Model| {
            let mut off = given.take_off.iter();
            off.any(|name| is_same_tag(name, &tag.name))
        };
        let off = known.iter().filter(is_off).map(|tag| tag.id).collect();
        self.take_tags(Subject::Person, &losing, off).await?;
        self.tell(&changes, pairs).await?;
        Ok(TagsChanged {
            changed: u32::try_from(changes.len()).unwrap_or(u32::MAX),
        })
    }

    /// Gives somebody exactly these tags, and takes every other one from them.
    pub(crate) async fn set_tags(
        &self,
        contact: ContactId,
        wanted: Vec<String>,
        actor: Actor,
    ) -> Result<(), Halt> {
        let held = self.hold(contact).await?;
        let held = held.filter(|row| row.removed_at.is_none());
        let whole = self.whole(&held.ok_or_else(person_not_found)?).await?;
        let has = whole.tags.iter().map(|tag| tag.name.clone());
        let is_wanted = |name: &String| wanted.iter().any(|one| is_same_tag(one.trim(), name));
        let take_off = has.filter(|name| !is_wanted(name)).collect();
        let change = ChangeTags {
            project: self.project,
            contacts: vec![contact],
            add: wanted,
            take_off,
            actor,
        };
        // One person is never too many of them.
        let given = change
            .check()
            .map_err(|error| DbErr::Custom(error.to_string()))??;
        self.tag(&change, &given).await.map(drop)
    }

    /// Takes everybody these ids lead to, each once. Whoever the project does not know is left out.
    async fn hold_everybody(&self, asked: &[ContactId]) -> Result<BTreeSet<Uuid>, Halt> {
        let ids = asked.iter().map(|id| id.uuid());
        let rows = person::Entity::find()
            .filter(self.persons().add(person::Column::ContactId.is_in(ids)))
            .all(self.txn.conn())
            .await?;
        let mains = rows
            .iter()
            .map(|row| row.merged_into.unwrap_or(row.contact_id));
        let mains: BTreeSet<Uuid> = mains.collect();
        let held = self.hold_all(mains).await?;
        if held.iter().any(|row| row.merged_into.is_some()) {
            return Err(Halt::Overtaken);
        }
        let here = held.iter().filter(|row| row.removed_at.is_none());
        Ok(here.map(|row| row.contact_id).collect())
    }

    pub(crate) async fn tags(&self) -> Result<Vec<tag::Model>, DbErr> {
        tag::Entity::find()
            .filter(tag::Column::WorkspaceId.eq(self.workspace()))
            .filter(tag::Column::ProjectId.eq(self.project.uuid()))
            .all(self.txn.conn())
            .await
    }

    /// The names of the tags each of these people has.
    async fn tags_of_everybody(
        &self,
        people: &BTreeSet<Uuid>,
    ) -> Result<BTreeMap<Uuid, Vec<String>>, DbErr> {
        let nobody = people.iter().map(|person| (*person, Vec::new()));
        let mut had: BTreeMap<Uuid, Vec<String>> = nobody.collect();
        for (person, tag) in self.tags_given(Subject::Person, people).await? {
            had.entry(person).or_default().push(tag.name);
        }
        Ok(had)
    }

    /// The tags of the project with these in it, by their form.
    pub(crate) async fn with_tags(
        &self,
        known: Vec<tag::Model>,
        wanted: &BTreeMap<String, &String>,
    ) -> Result<Vec<tag::Model>, Halt> {
        let is_known = |known: &[tag::Model], form: &str| known.iter().any(|one| one.form == form);
        if wanted.keys().all(|form| is_known(&known, form)) {
            return Ok(known);
        }
        // Whoever makes a tag takes those that are there first. So of two at once the second counts the tags of the first.
        let known = self.hold_tags().await?;
        let new = wanted.iter().filter(|(form, _)| !is_known(&known, form));
        let new: Vec<tag::ActiveModel> = new.map(|(form, name)| self.a_tag(form, name)).collect();
        if known.len() + new.len() > MOST_IN_PROJECT {
            return Err(too_many_in_project());
        }
        let once = OnConflict::new().do_nothing().to_owned();
        tag::Entity::insert_many(new)
            .on_conflict(once)
            .exec_without_returning(self.txn.conn())
            .await?;
        Ok(self.tags().await?)
    }

    fn a_tag(&self, form: &str, name: &str) -> tag::ActiveModel {
        tag::ActiveModel {
            workspace_id: Set(self.workspace()),
            id: Set(self.cx.ids().next()),
            project_id: Set(self.project.uuid()),
            name: Set(name.to_owned()),
            form: Set(form.to_owned()),
        }
    }

    /// The tags these people or companies have, each with whose it is.
    pub(crate) async fn tags_given(
        &self,
        subject: Subject,
        ids: &BTreeSet<Uuid>,
    ) -> Result<Vec<(Uuid, tag::Model)>, DbErr> {
        let ids = ids.iter().copied();
        let given = tagged::Entity::find()
            .filter(
                self.tagged(subject)
                    .add(tagged::Column::SubjectId.is_in(ids)),
            )
            .all(self.txn.conn())
            .await?;
        if given.is_empty() {
            return Ok(Vec::new());
        }
        let tags = self.tags().await?;
        let given = given.into_iter().filter_map(|one| {
            let tag = tags.iter().find(|tag| tag.id == one.tag_id)?;
            Some((one.subject_id, tag.clone()))
        });
        Ok(given.collect())
    }

    /// Gives people or companies tags, each an id and the tag it gets.
    pub(crate) async fn give_tags(
        &self,
        subject: Subject,
        gives: Vec<(Uuid, Uuid)>,
    ) -> Result<(), Halt> {
        for some in gives.chunks(AT_ONCE) {
            let rows = some.iter().map(|(id, tag)| tagged::ActiveModel {
                workspace_id: Set(self.workspace()),
                tag_id: Set(*tag),
                subject: Set(subject),
                subject_id: Set(*id),
                project_id: Set(self.project.uuid()),
            });
            let once = OnConflict::new().do_nothing().to_owned();
            let written = tagged::Entity::insert_many(rows)
                .on_conflict(once)
                .exec_without_returning(self.txn.conn())
                .await;
            written.map_err(|error| match error.sql_err() {
                // Somebody took the tag out of the project since it was read.
                Some(SqlErr::ForeignKeyConstraintViolation(_)) => Halt::Overtaken,
                _ => error.into(),
            })?;
        }
        Ok(())
    }

    /// Takes these tags from each of these people or companies.
    pub(crate) async fn take_tags(
        &self,
        subject: Subject,
        ids: &[Uuid],
        tags: Vec<Uuid>,
    ) -> Result<(), DbErr> {
        if ids.is_empty() || tags.is_empty() {
            return Ok(());
        }
        let theirs = self
            .tagged(subject)
            .add(tagged::Column::SubjectId.is_in(ids.iter().copied()))
            .add(tagged::Column::TagId.is_in(tags));
        tagged::Entity::delete_many()
            .filter(theirs)
            .exec(self.txn.conn())
            .await
            .map(drop)
    }

    /// Notes when they changed, and tells each change.
    async fn tell(&self, changes: &[Change], gives: Vec<(Uuid, Uuid)>) -> Result<(), DbErr> {
        use person::Column as C;
        let ids = changes.iter().map(|one| one.person);
        person::Entity::update_many()
            .col_expr(C::UpdatedAt, Expr::value(self.now()))
            .filter(self.persons().add(C::ContactId.is_in(ids)))
            .exec(self.txn.conn())
            .await?;
        for one in changes {
            let updated = ContactUpdated {
                contact_id: ContactId(one.person),
                project_id: self.project,
                parts: vec![ContactPart::Tags],
            };
            self.emit(&updated).await?;
        }
        for (person, tag) in gives {
            let added = TagAdded {
                contact_id: ContactId(person),
                project_id: self.project,
                tag_id: TagId(tag),
            };
            self.emit(&added).await?;
        }
        Ok(())
    }
}

/// What changes for each of these people, or the refusal when one of them would have too many. A tag that is given and
/// taken in one call is not given.
fn changes(had: &BTreeMap<Uuid, Vec<String>>, given: &GivenTags) -> Result<Vec<Change>, Halt> {
    let is_in = |tags: &[String], name: &str| tags.iter().any(|one| is_same_tag(one, name));
    let mut changes = Vec::new();
    for (person, tags) in had {
        let gets = given.add.iter();
        let gets = gets.filter(|name| !is_in(tags, name) && !is_in(&given.take_off, name));
        let gets: Vec<String> = gets.cloned().collect();
        let loses = tags.iter().filter(|name| is_in(&given.take_off, name));
        let loses = loses.count();
        let has_more = gets.len() > loses;
        if has_more && tags.len() + gets.len() - loses > MAX_TAGS {
            return Err(too_many_tags().into());
        }
        if !gets.is_empty() || loses > 0 {
            changes.push(Change {
                person: *person,
                gets,
                loses: loses > 0,
            });
        }
    }
    Ok(changes)
}

fn too_many_in_project() -> Halt {
    let message = format!("would give the project more than {MOST_IN_PROJECT} tags");
    let path = "add".to_owned();
    check_details(vec![FieldProblem { path, message }]).into()
}
