// SPDX-License-Identifier: Apache-2.0
//! The tags of a project as a list: how many people have each, another name for one, two that become one, and one that
//! goes. None of it is a change of a person, so nobody is told about each of them.

use std::collections::BTreeMap;

use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_db::DbErr;
use ever_pinler_people_api::TAG_LENGTH;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{ExprTrait as _, OnConflict, Query, SelectStatement};
use sea_orm::{Condition, QuerySelect as _, QueryTrait as _};

use super::{Halt, People, tags};
use crate::tables::kinds::Subject;
use crate::tables::{company, person, tag, tagged};

fn tag_not_found() -> Halt {
    Problem::not_found("Tag was not found.").into()
}

fn check_tag(path: &str, message: impl Into<String>) -> Halt {
    let path = path.to_owned();
    let message = message.into();
    let errors = vec![FieldProblem { path, message }];
    Problem::invalid("Check this tag.", errors).into()
}

fn tag_taken(other: &tag::Model) -> Halt {
    let sentence = format!(
        "This project has the tag {} already. Join the two instead.",
        other.name
    );
    let problem = Problem::conflict("tag_taken", sentence);
    problem.with("tag", other.id.to_string()).into()
}

/// A tag with how many people and how many companies have it.
#[derive(Debug, Clone)]
pub(crate) struct CountedTag {
    pub(crate) tag: tag::Model,
    pub(crate) people: u64,
    pub(crate) companies: u64,
}

impl People<'_> {
    /// The tags of the project in the order of the alphabet, each with who has it. The made-up ones are not counted.
    pub(crate) async fn tag_list(&self) -> Result<Vec<CountedTag>, DbErr> {
        let people = person::Entity::find()
            .select_only()
            .column(person::Column::ContactId)
            .filter(self.here().add(person::Column::Example.eq(false)))
            .into_query();
        let companies = company::Entity::find()
            .select_only()
            .column(company::Column::Id)
            .filter(self.companies().add(company::Column::Example.eq(false)))
            .into_query();
        let people = self.having_each_tag(Subject::Person, people).await?;
        let companies = self.having_each_tag(Subject::Company, companies).await?;
        let mut tags = self.tags().await?;
        tags.sort_by(|one, other| one.form.cmp(&other.form));
        let count = |counts: &BTreeMap<Uuid, i64>, tag: &tag::Model| {
            let count = counts.get(&tag.id).copied().unwrap_or_default();
            count.unsigned_abs()
        };
        let counted = tags.into_iter().map(|tag| CountedTag {
            people: count(&people, &tag),
            companies: count(&companies, &tag),
            tag,
        });
        Ok(counted.collect())
    }

    /// How many of these people or companies have each tag.
    async fn having_each_tag(
        &self,
        subject: Subject,
        among: SelectStatement,
    ) -> Result<BTreeMap<Uuid, i64>, DbErr> {
        use tagged::Column as C;
        let among = self.tagged(subject).add(C::SubjectId.in_subquery(among));
        let counts: Vec<(Uuid, i64)> = tagged::Entity::find()
            .select_only()
            .column(C::TagId)
            .column_as(C::SubjectId.count(), "having")
            .filter(among)
            .group_by(C::TagId)
            .into_tuple()
            .all(self.txn.conn())
            .await?;
        Ok(counts.into_iter().collect())
    }

    /// Every tag of the project, held for the rest of the transaction: whoever makes one waits.
    pub(super) async fn hold_tags(&self) -> Result<Vec<tag::Model>, DbErr> {
        tag::Entity::update_many()
            .col_expr(tag::Column::Name, Expr::col(tag::Column::Name))
            .filter(self.of_the_project())
            .exec(self.txn.conn())
            .await?;
        self.tags().await
    }

    fn of_the_project(&self) -> Condition {
        Condition::all()
            .add(tag::Column::WorkspaceId.eq(self.workspace()))
            .add(tag::Column::ProjectId.eq(self.project.uuid()))
    }

    pub(crate) async fn rename_tag(&self, tag: Uuid, name: &str) -> Result<(), Halt> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > TAG_LENGTH {
            let message = format!("must be 1 to {TAG_LENGTH} characters");
            return Err(check_tag("name", message));
        }
        let known = self.hold_tags().await?;
        if !known.iter().any(|one| one.id == tag) {
            return Err(tag_not_found());
        }
        let form = tags::form(name);
        let other = known.iter().find(|one| one.form == form && one.id != tag);
        if let Some(other) = other {
            return Err(tag_taken(other));
        }
        tag::Entity::update_many()
            .col_expr(tag::Column::Name, Expr::value(name))
            .col_expr(tag::Column::Form, Expr::value(form))
            .filter(self.of_the_project().add(tag::Column::Id.eq(tag)))
            .exec(self.txn.conn())
            .await?;
        Ok(())
    }

    /// Everybody with the first tag has the second one from now on, and the first is gone.
    pub(crate) async fn join_tags(&self, goes: Uuid, stays: Uuid) -> Result<(), Halt> {
        if goes == stays {
            return Err(check_tag("joinInto", "must be another tag"));
        }
        let known = self.hold_tags().await?;
        let is_known = |tag: Uuid| known.iter().any(|one| one.id == tag);
        if !is_known(goes) {
            return Err(tag_not_found());
        }
        if !is_known(stays) {
            return Err(check_tag("joinInto", "must be a tag of this project"));
        }
        let goes = self.part_from_givers(goes).await?;
        self.copy_tag(goes, stays).await?;
        Ok(self.drop_tag(goes).await?)
    }

    /// Gives a tag that goes another id. That waits for everybody who is giving it to somebody at this moment, and whoever
    /// comes later does not find it.
    async fn part_from_givers(&self, tag: Uuid) -> Result<Uuid, DbErr> {
        let parted = self.cx.ids().next();
        tag::Entity::update_many()
            .col_expr(tag::Column::Id, Expr::value(parted))
            .filter(self.of_the_project().add(tag::Column::Id.eq(tag)))
            .exec(self.txn.conn())
            .await?;
        Ok(parted)
    }

    /// Gives everybody and every company with one tag another one too.
    async fn copy_tag(&self, from: Uuid, to: Uuid) -> Result<(), Halt> {
        use tagged::Column as C;
        let with_other = Query::select()
            .column(C::WorkspaceId)
            .expr(Expr::value(to))
            .columns([C::Subject, C::SubjectId, C::ProjectId])
            .from(tagged::Entity)
            .and_where(Expr::col(C::WorkspaceId).eq(self.workspace()))
            .and_where(Expr::col(C::TagId).eq(from))
            .to_owned();
        let mut copies = Query::insert();
        copies.into_table(tagged::Entity).columns([
            C::WorkspaceId,
            C::TagId,
            C::Subject,
            C::SubjectId,
            C::ProjectId,
        ]);
        let from_the_other = copies.select_from(with_other);
        from_the_other.map_err(|error| DbErr::Custom(error.to_string()))?;
        copies.on_conflict(OnConflict::new().do_nothing().to_owned());
        self.txn.conn().execute(&copies).await?;
        Ok(())
    }

    /// Takes a tag out of the project. Whoever has it loses it with the row of the tag.
    pub(crate) async fn remove_tag(&self, tag: Uuid) -> Result<(), Halt> {
        let known = self.hold_tags().await?;
        if !known.iter().any(|one| one.id == tag) {
            return Err(tag_not_found());
        }
        Ok(self.drop_tag(tag).await?)
    }

    async fn drop_tag(&self, tag: Uuid) -> Result<(), DbErr> {
        tag::Entity::delete_many()
            .filter(self.of_the_project().add(tag::Column::Id.eq(tag)))
            .exec(self.txn.conn())
            .await
            .map(drop)
    }
}
