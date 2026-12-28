// SPDX-License-Identifier: Apache-2.0
//! The list of the companies a project knows, each with how many of its people are known, its tags and what it uses.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_db::DbErr;
use ever_pinler_people_api::CompanyId;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Func, NullOrdering, Order};
use sea_orm::{QueryOrder as _, QuerySelect as _};
use time::OffsetDateTime;

use super::facts::TECHNOLOGY;
use crate::paging::{Place, Stands, holds_each_word};
use crate::people::{Halt, People};
use crate::tables::company::{self, Column as C};
use crate::tables::kinds::Subject;
use crate::tables::{person, tag};

/// By what a list of companies is sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sorted {
    Added,
    /// By their name, and by the site of one without a name.
    Name,
    Changed,
}

impl Sorted {
    fn by(self) -> Expr {
        match self {
            Self::Added => Expr::col(C::CreatedAt),
            Self::Name => Func::coalesce([Expr::col(C::Form), Expr::col(C::Site)]).into(),
            Self::Changed => Expr::col(C::UpdatedAt),
        }
    }

    fn of(self, company: &company::Model) -> Option<Stands> {
        match self {
            Self::Added => Some(Stands::Moment(company.created_at)),
            Self::Name => {
                let name = company.form.as_ref().or(company.site.as_ref());
                name.cloned().map(Stands::Text)
            }
            Self::Changed => Some(Stands::Moment(company.updated_at)),
        }
    }

    /// Whether moments are sorted, and not texts.
    pub(crate) const fn is_a_moment(self) -> bool {
        !matches!(self, Self::Name)
    }
}

/// Which part of the list somebody wants.
#[derive(Debug, Clone)]
pub(crate) struct Wanted {
    /// Each word has to be somewhere in the name or the site.
    pub(crate) search: String,
    pub(crate) sorted: Sorted,
    /// The highest or the latest first.
    pub(crate) downward: bool,
    pub(crate) after: Option<Place>,
    pub(crate) limit: u64,
}

/// A part of the list.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub(crate) companies: Vec<Listed>,
    /// The place of the last one, when one comes after it.
    pub(crate) next: Option<Place>,
}

/// The people of a company as numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Staff {
    /// How many people the project knows there. Made-up ones only count where the company is made up too.
    pub(crate) people: u64,
    pub(crate) last_heard_at: Option<OffsetDateTime>,
    pub(crate) last_written_at: Option<OffsetDateTime>,
}

impl Staff {
    fn with(self, other: Self) -> Self {
        Self {
            people: self.people + other.people,
            last_heard_at: self.last_heard_at.max(other.last_heard_at),
            last_written_at: self.last_written_at.max(other.last_written_at),
        }
    }
}

/// A company with what a list shows of it.
#[derive(Debug, Clone)]
pub(crate) struct Listed {
    pub(crate) row: company::Model,
    pub(crate) staff: Staff,
    /// In the order of the alphabet.
    pub(crate) tags: Vec<tag::Model>,
    /// What it uses, in the order of the alphabet.
    pub(crate) technologies: Vec<String>,
    /// The company it belongs to.
    pub(crate) owner: Option<company::Model>,
}

/// The company somebody works at, how many of them are made up or not, and when they were last heard from and written to.
type Counted = (
    Uuid,
    bool,
    i64,
    Option<OffsetDateTime>,
    Option<OffsetDateTime>,
);

impl People<'_> {
    pub(crate) async fn list_companies(&self, wanted: &Wanted) -> Result<Found, DbErr> {
        let sorted = wanted.sorted;
        let after = wanted.after.as_ref().map(|after| {
            let here = |stands: &Stands| match stands {
                Stands::Moment(at) => Expr::value(*at),
                Stands::Text(text) => Expr::value(text.clone()),
            };
            after.onward(&sorted.by(), C::Id, here, wanted.downward)
        });
        let among = self
            .companies()
            .add(holds_each_word(C::SearchForm, &wanted.search))
            .add_option(after);
        let way = if wanted.downward {
            Order::Desc
        } else {
            Order::Asc
        };
        let mut rows = company::Entity::find()
            .filter(among)
            .order_by_with_nulls(sorted.by(), way, NullOrdering::Last)
            .order_by_asc(C::Id)
            .limit(wanted.limit + 1)
            .all(self.txn.conn())
            .await?;
        let of_page = usize::try_from(wanted.limit).unwrap_or(usize::MAX);
        let has_more = rows.len() > of_page;
        rows.truncate(of_page);
        let last = rows.last().filter(|_| has_more);
        let next = last.map(|last| Place {
            id: last.id,
            stands: sorted.of(last),
        });
        let companies = self.with_staff(rows).await?;
        Ok(Found { companies, next })
    }

    /// How many companies the project knows, of those in which every word of the search is. Made-up ones are not counted.
    pub(crate) async fn count_companies(&self, search: &str) -> Result<u64, DbErr> {
        let among = self
            .companies()
            .add(holds_each_word(C::SearchForm, search))
            .add(C::Example.eq(false));
        let found = company::Entity::find().filter(among);
        found.count(self.txn.conn()).await
    }

    /// One company, or the refusal when the project does not know it.
    pub(crate) async fn one_company(&self, id: CompanyId) -> Result<Listed, Halt> {
        let found = company::Entity::find().filter(self.companies().add(C::Id.eq(id.uuid())));
        let row = found.one(self.txn.conn()).await?;
        let row = row.ok_or_else(ever_pinler_people_api::company_not_found)?;
        let listed = self.with_staff(vec![row]).await?.pop();
        listed.ok_or(Halt::Overtaken)
    }

    /// These companies with what a list shows of each, in their order.
    async fn with_staff(&self, rows: Vec<company::Model>) -> Result<Vec<Listed>, DbErr> {
        let ids: BTreeSet<Uuid> = rows.iter().map(|row| row.id).collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let counted = self.staff_of(&ids).await?;
        let mut tags = self.tags_of_companies(&ids).await?;
        let owners = rows.iter().filter_map(|row| row.belongs_to).collect();
        let owners = self.companies_by_id(owners).await?;
        let names = [TECHNOLOGY];
        let uses = self
            .known_facts(Subject::Company, &ids, Some(&names))
            .await?;
        let listed = rows.into_iter().map(|row| {
            let real = counted.get(&(row.id, false)).copied().unwrap_or_default();
            let made_up = counted.get(&(row.id, true)).filter(|_| row.example);
            let theirs = uses.iter().filter(|fact| fact.subject_id == row.id);
            let theirs = theirs.filter_map(|fact| fact.text.clone());
            let mut technologies: Vec<String> = theirs.collect();
            technologies.sort_by_cached_key(|name| name.to_lowercase());
            Listed {
                staff: real.with(made_up.copied().unwrap_or_default()),
                tags: tags.remove(&row.id).unwrap_or_default(),
                technologies,
                owner: row.belongs_to.and_then(|id| owners.get(&id).cloned()),
                row,
            }
        });
        Ok(listed.collect())
    }

    /// The people of each of these companies, the made-up ones by themselves.
    async fn staff_of(
        &self,
        companies: &BTreeSet<Uuid>,
    ) -> Result<BTreeMap<(Uuid, bool), Staff>, DbErr> {
        use person::Column as P;
        let there = P::CompanyId.is_in(companies.iter().copied());
        let counted: Vec<Counted> = person::Entity::find()
            .select_only()
            .column(P::CompanyId)
            .column(P::Example)
            .column_as(P::ContactId.count(), "people")
            .column_as(P::LastHeardAt.max(), "last_heard_at")
            .column_as(P::LastWrittenAt.max(), "last_written_at")
            .filter(self.here().add(there))
            .group_by(P::CompanyId)
            .group_by(P::Example)
            .into_tuple()
            .all(self.txn.conn())
            .await?;
        let staff = counted
            .into_iter()
            .map(|(company, example, people, heard, written)| {
                let staff = Staff {
                    people: people.unsigned_abs(),
                    last_heard_at: heard,
                    last_written_at: written,
                };
                ((company, example), staff)
            });
        Ok(staff.collect())
    }
}
