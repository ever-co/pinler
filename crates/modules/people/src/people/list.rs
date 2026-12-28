// SPDX-License-Identifier: Apache-2.0
//! The list of the people a project knows: searched, sorted, a page at a time.

use std::collections::BTreeSet;

use ever_pinler_db::DbErr;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Func, NullOrdering, Order};
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _};

use super::People;
use super::whole::Whole;
use crate::paging::{Place, Stands, holds_each_word};
use crate::tables::person::{self, Column as C};

/// By what a list is sorted. Whoever has nothing there comes last, whichever way it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sorted {
    Added,
    Name,
    Company,
    LastHeard,
    Changed,
}

impl Sorted {
    /// What the database sorts.
    fn by(self) -> Expr {
        match self {
            Self::Added => Expr::col(C::CreatedAt),
            Self::Name => Expr::col(C::NameForm),
            Self::Company => Func::lower(Expr::col(C::Company)).into(),
            Self::LastHeard => Expr::col(C::LastHeardAt),
            Self::Changed => Expr::col(C::UpdatedAt),
        }
    }

    /// What somebody has there.
    fn of(self, person: &person::Model) -> Option<Stands> {
        match self {
            Self::Added => Some(Stands::Moment(person.created_at)),
            Self::Name => person.name_form.clone().map(Stands::Text),
            Self::Company => person.company.clone().map(Stands::Text),
            Self::LastHeard => person.last_heard_at.map(Stands::Moment),
            Self::Changed => Some(Stands::Moment(person.updated_at)),
        }
    }

    /// Whether moments are sorted, and not texts.
    pub(crate) const fn is_a_moment(self) -> bool {
        matches!(self, Self::Added | Self::LastHeard | Self::Changed)
    }

    /// The same value the way the database compares it.
    fn compared(self, value: &Stands) -> Expr {
        match value {
            Stands::Moment(at) => Expr::value(*at),
            Stands::Text(text) if self == Self::Company => {
                Func::lower(Expr::value(text.clone())).into()
            }
            Stands::Text(text) => Expr::value(text.clone()),
        }
    }
}

/// Which people a list is about.
#[derive(Debug, Clone, Default)]
pub(crate) struct Among {
    /// Each word has to be somewhere in their name, address, company or login.
    pub(crate) search: String,
    /// The company they work at.
    pub(crate) company: Option<Uuid>,
}

/// Which part of the list somebody wants.
#[derive(Debug, Clone)]
pub(crate) struct Wanted {
    pub(crate) among: Among,
    pub(crate) sorted: Sorted,
    /// The highest or the latest first.
    pub(crate) downward: bool,
    pub(crate) after: Option<Place>,
    pub(crate) limit: u64,
}

/// A part of the list.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub(crate) people: Vec<Whole>,
    /// The place of the last one, when somebody comes after them.
    pub(crate) next: Option<Place>,
}

/// How many people there are. The made-up ones are in neither number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Numbers {
    pub(crate) people: u64,
    pub(crate) with_address: u64,
}

impl People<'_> {
    /// Everybody of the project, and not who was removed or is somebody else by now.
    pub(crate) fn here(&self) -> Condition {
        self.persons()
            .add(C::MergedInto.is_null())
            .add(C::RemovedAt.is_null())
    }

    fn among(&self, among: &Among) -> Condition {
        let company = among.company.map(|company| C::CompanyId.eq(company));
        self.here()
            .add(holds_each_word(C::SearchForm, &among.search))
            .add_option(company)
    }

    pub(crate) async fn list(&self, wanted: &Wanted) -> Result<Found, DbErr> {
        let sorted = wanted.sorted;
        let after = wanted.after.as_ref().map(|after| {
            let here = |stands: &Stands| sorted.compared(stands);
            after.onward(&sorted.by(), C::ContactId, here, wanted.downward)
        });
        let among = self.among(&wanted.among).add_option(after);
        let way = if wanted.downward {
            Order::Desc
        } else {
            Order::Asc
        };
        let ids: Vec<Uuid> = person::Entity::find()
            .select_only()
            .column(C::ContactId)
            .filter(among)
            .order_by_with_nulls(sorted.by(), way, NullOrdering::Last)
            .order_by_asc(C::ContactId)
            .limit(wanted.limit + 1)
            .into_tuple()
            .all(self.txn.conn())
            .await?;
        let of_page = usize::try_from(wanted.limit).unwrap_or(usize::MAX);
        let has_more = ids.len() > of_page;
        let page: BTreeSet<Uuid> = ids.iter().take(of_page).copied().collect();
        let mut wholes = self.wholes(&page).await?;
        let people = ids.iter().filter_map(|id| wholes.remove(id));
        let people: Vec<Whole> = people.collect();
        let last = people.last().filter(|_| has_more);
        let next = last.map(|last| Place {
            id: last.person.contact_id,
            stands: sorted.of(&last.person),
        });
        Ok(Found { people, next })
    }

    /// How many of these people the project knows.
    pub(crate) async fn count(&self, among: &Among) -> Result<Numbers, DbErr> {
        let among = self.among(among).add(C::Example.eq(false));
        let counted: Option<(i64, i64)> = person::Entity::find()
            .select_only()
            .column_as(C::ContactId.count(), "people")
            .column_as(C::Address.count(), "with_address")
            .filter(among)
            .into_tuple()
            .one(self.txn.conn())
            .await?;
        let (people, with_address) = counted.unwrap_or_default();
        Ok(Numbers {
            people: people.unsigned_abs(),
            with_address: with_address.unsigned_abs(),
        })
    }
}
