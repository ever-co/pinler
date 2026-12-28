// SPDX-License-Identifier: Apache-2.0
//! The pairs of a project that wait for a person, and what somebody decides about one.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::actor::Actor;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::DbErr;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _, QueryTrait as _};

use crate::people::{Halt, People, Whole};
use crate::tables::duplicate::{self, Column as D, PairState};
use crate::tables::kinds::Subject;
use crate::tables::source::By;
use crate::tables::{company, person};

/// The last pair of a page. It says nothing about who is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Behind {
    pub(crate) sure: bool,
    pub(crate) id: Uuid,
}

impl Behind {
    pub(crate) fn text(self) -> String {
        let word = if self.sure { "sure" } else { "likely" };
        format!("{word}.{}", self.id)
    }

    pub(crate) fn read(text: &str) -> Option<Self> {
        let (word, id) = text.split_once('.')?;
        let sure = match word {
            "sure" => true,
            "likely" => false,
            _ => return None,
        };
        let id = Uuid::try_parse(id).ok()?;
        Some(Self { sure, id })
    }

    /// Everything behind it, where the sure ones come first and then the latest.
    fn onward(self) -> Condition {
        let beside = Condition::all()
            .add(D::Sure.eq(self.sure))
            .add(D::Id.lt(self.id));
        let less_sure = self.sure.then(|| D::Sure.eq(false));
        Condition::any().add(beside).add_option(less_sure)
    }
}

/// The two of a pair, the one the project knew first at the beginning.
#[derive(Debug, Clone)]
pub(crate) enum Two {
    People(Box<[Whole; 2]>),
    Companies(Box<[company::Model; 2]>),
}

#[derive(Debug, Clone)]
pub(crate) struct Duplicate {
    pub(crate) row: duplicate::Model,
    pub(crate) two: Two,
}

/// A part of the list.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub(crate) pairs: Vec<Duplicate>,
    pub(crate) next: Option<Behind>,
}

fn pair_not_found() -> Halt {
    Problem::not_found("Pair was not found.").into()
}

/// Both of a pair out of these, the older one first.
fn both<T: Clone, K: Ord>(
    all: &BTreeMap<Uuid, T>,
    row: &duplicate::Model,
    since: impl Fn(&T) -> K,
) -> Option<Box<[T; 2]>> {
    let (one, other) = (all.get(&row.one)?, all.get(&row.other)?);
    let two = if since(one) <= since(other) {
        [one, other]
    } else {
        [other, one]
    };
    Some(Box::new(two.map(T::clone)))
}

impl People<'_> {
    /// Every pair of which both are still there. Whoever was merged or removed since is asked about no more.
    fn there(&self, subject: Subject) -> Condition {
        let ids = match subject {
            Subject::Person => person::Entity::find()
                .select_only()
                .column(person::Column::ContactId)
                .filter(self.here())
                .into_query(),
            Subject::Company => company::Entity::find()
                .select_only()
                .column(company::Column::Id)
                .filter(self.companies())
                .into_query(),
        };
        self.duplicates(subject)
            .add(D::One.in_subquery(ids.clone()))
            .add(D::Other.in_subquery(ids))
    }

    fn waiting(&self, subject: Subject) -> Condition {
        self.there(subject).add(D::State.eq(PairState::Open))
    }

    /// The pairs nobody decided about, the sure ones first and then the latest.
    pub(crate) async fn list_duplicates(
        &self,
        subject: Subject,
        after: Option<Behind>,
        limit: u64,
    ) -> Result<Found, DbErr> {
        let after = after.map(Behind::onward);
        let mut rows = duplicate::Entity::find()
            .filter(self.waiting(subject).add_option(after))
            .order_by_desc(D::Sure)
            .order_by_desc(D::Id)
            .limit(limit + 1)
            .all(self.txn.conn())
            .await?;
        let of_page = usize::try_from(limit).unwrap_or(usize::MAX);
        let has_more = rows.len() > of_page;
        rows.truncate(of_page);
        let last = rows.last().filter(|_| has_more);
        let next = last.map(|row| Behind {
            sure: row.sure,
            id: row.id,
        });
        let pairs = self.with_both(subject, rows).await?;
        Ok(Found { pairs, next })
    }

    /// The one pair with this id, of people or of companies, when nobody decided about it.
    pub(crate) async fn waiting_pair(&self, pair: Uuid) -> Result<Found, DbErr> {
        let mut pairs = Vec::new();
        for subject in [Subject::Person, Subject::Company] {
            let rows = duplicate::Entity::find()
                .filter(self.waiting(subject).add(D::Id.eq(pair)))
                .all(self.txn.conn())
                .await?;
            pairs.extend(self.with_both(subject, rows).await?);
        }
        Ok(Found { pairs, next: None })
    }

    pub(crate) async fn count_duplicates(&self, subject: Subject) -> Result<u64, DbErr> {
        let waiting = duplicate::Entity::find().filter(self.waiting(subject));
        waiting.count(self.txn.conn()).await
    }

    /// Notes that these two are different, so that nobody is asked about them again. Said twice, the first time counts.
    pub(crate) async fn keep_apart(&self, pair: Uuid, actor: &Actor) -> Result<Duplicate, Halt> {
        let found = duplicate::Entity::find()
            .filter(D::WorkspaceId.eq(self.workspace()))
            .filter(D::ProjectId.eq(self.project.uuid()))
            .filter(D::Id.eq(pair))
            .one(self.txn.conn())
            .await?;
        let subject = found.ok_or_else(pair_not_found)?.subject;
        duplicate::Entity::update_many()
            .col_expr(D::State, Expr::value(PairState::Different))
            .col_expr(D::DecidedBy, Expr::value(By(actor.clone())))
            .col_expr(D::DecidedAt, Expr::value(self.now()))
            .filter(self.waiting(subject).add(D::Id.eq(pair)))
            .exec(self.txn.conn())
            .await?;
        let rows = duplicate::Entity::find()
            .filter(self.there(subject).add(D::Id.eq(pair)))
            .all(self.txn.conn())
            .await?;
        let mut pairs = self.with_both(subject, rows).await?;
        pairs.pop().ok_or_else(pair_not_found)
    }

    /// These pairs with the two each of them is about.
    async fn with_both(
        &self,
        subject: Subject,
        rows: Vec<duplicate::Model>,
    ) -> Result<Vec<Duplicate>, DbErr> {
        let ids: BTreeSet<Uuid> = rows.iter().flat_map(|row| [row.one, row.other]).collect();
        if subject == Subject::Person {
            let people = self.wholes(&ids).await?;
            let since = |whole: &Whole| (whole.person.created_at, whole.person.contact_id);
            let pairs = rows.into_iter().filter_map(|row| {
                let two = Two::People(both(&people, &row, since)?);
                Some(Duplicate { row, two })
            });
            return Ok(pairs.collect());
        }
        let companies = self.companies_by_id(ids).await?;
        let since = |company: &company::Model| (company.created_at, company.id);
        let pairs = rows.into_iter().filter_map(|row| {
            let two = Two::Companies(both(&companies, &row, since)?);
            Some(Duplicate { row, two })
        });
        Ok(pairs.collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_of_a_pair_is_read_back_as_it_was_written() {
        for sure in [true, false] {
            let behind = Behind {
                sure,
                id: Uuid::from_u128(7),
            };
            assert_eq!(Behind::read(&behind.text()), Some(behind));
        }
        let id = Uuid::from_u128(7);
        for text in ["", "sure", "sure.", "maybe.7", &id.to_string()] {
            assert_eq!(Behind::read(text), None, "{text}");
        }
    }
}
