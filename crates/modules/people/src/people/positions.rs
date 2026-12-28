// SPDX-License-Identifier: Apache-2.0
//! Where somebody works and where they worked before, as people of the project write it down.
//!
//! Where they work now is a fact and stands on their row, because rules ask for it. What was before is only told.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::FieldProblem;
use ever_pinler_db::DbErr;
use ever_pinler_people_api::{
    CompanyDomain, ContactId, ContactPart, FindOrCreateCompany, check_details, person_not_found,
};
use sea_orm::entity::prelude::*;
use sea_orm::{IntoActiveModel as _, QueryOrder as _};
use time::Date;

use super::details::ROLE;
use super::whole::Whole;
use super::{Halt, People, typed_by};
use crate::companies::Meant;
use crate::or_nothing::OrNothing;
use crate::tables::kinds::Subject;
use crate::tables::position::{self, Column as C};
use crate::tables::source::By;
use crate::tables::{company, fact};

const COMPANY: DeclName = DeclName::from_static("people.company");

/// How many earlier positions somebody has.
const MOST: usize = 20;

/// The longest name of a role, a product or a person, in characters.
pub(super) const NAME_LENGTH: usize = 200;

/// The company of a position: one the project has, or one by what is known of it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum At {
    Known(Uuid),
    Named {
        site: Option<String>,
        name: Option<String>,
    },
}

/// A position as somebody types it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Position {
    /// Where it stands in what they sent.
    pub(crate) path: String,
    pub(crate) at: Option<At>,
    pub(crate) role: Option<String>,
    pub(crate) from: Option<Date>,
    pub(crate) to: Option<Date>,
}

/// Where somebody works and worked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Positions {
    /// Where they work now. Left out it stays, and nothing in it means nowhere.
    pub(crate) present: Option<OrNothing<Position>>,
    /// All the others.
    pub(crate) earlier: Vec<Position>,
}

impl Positions {
    fn all(&self) -> impl Iterator<Item = &Position> {
        let present = self.present.iter().filter_map(OrNothing::this);
        self.earlier.iter().chain(present)
    }

    fn all_mut(&mut self) -> impl Iterator<Item = &mut Position> {
        let present = self.present.iter_mut().filter_map(OrNothing::this_mut);
        self.earlier.iter_mut().chain(present)
    }
}

/// A position as somebody reads it.
#[derive(Debug, Clone)]
pub(crate) struct Known {
    pub(crate) company: Option<company::Model>,
    pub(crate) role: Option<String>,
    pub(crate) from: Option<Date>,
    pub(crate) to: Option<Date>,
}

/// Where somebody works, and where they worked before, the latest first.
#[derive(Debug, Clone)]
pub(crate) struct Career {
    pub(crate) present: Option<Known>,
    pub(crate) earlier: Vec<Known>,
}

/// What tells two earlier positions apart.
type Told<'a> = (Uuid, Option<&'a str>, Option<Date>, Option<Date>);

fn told(row: &position::Model) -> Told<'_> {
    (
        row.company_id,
        row.role.as_deref(),
        row.from_day,
        row.to_day,
    )
}

/// Somebody who was two people can have the same position twice, and is told it once.
fn each_once(rows: Vec<position::Model>) -> Vec<position::Model> {
    let mut once: Vec<position::Model> = Vec::new();
    for row in rows {
        if !once.iter().any(|other| told(other) == told(&row)) {
            once.push(row);
        }
    }
    once
}

impl People<'_> {
    /// Writes where somebody works and worked. The earlier positions are exactly these afterwards.
    pub(crate) async fn save_positions(
        &self,
        contact: ContactId,
        mut wanted: Positions,
        actor: &Actor,
    ) -> Result<(), Halt> {
        self.check_positions(&mut wanted, actor)?;
        let held = self.hold(contact).await?;
        let held = held.filter(|row| row.removed_at.is_none());
        let mut whole = self.whole(&held.ok_or_else(person_not_found)?).await?;
        let there = self.earlier_positions(&whole).await?;
        // Somebody who was two people can have more. Those may stay.
        let had = each_once(there.clone()).len();
        if wanted.earlier.len() > MOST.max(had) {
            let message = format!("may hold at most {MOST}");
            let path = "earlier".to_owned();
            return Err(check_details(vec![FieldProblem { path, message }]).into());
        }
        let companies = self
            .companies_of(&wanted, whole.person.example, actor)
            .await?;
        let company = |position: &Position| {
            let at = position.at.as_ref();
            at.and_then(|at| companies.get(at))
        };
        let mut earlier = Vec::new();
        for one in &wanted.earlier {
            let id = company(one).ok_or(Halt::Overtaken)?.id;
            earlier.push(self.a_position(whole.person.contact_id, id, one, actor));
        }
        let mut parts = Vec::new();
        if self.write_earlier(there, earlier).await? {
            parts.push(ContactPart::Facts);
        }
        if let Some(present) = &wanted.present {
            let there = present.this().and_then(company);
            let written = self.write_present(&mut whole, there, present.this(), actor);
            parts.extend(written.await?);
        }
        parts.sort_unstable();
        parts.dedup();
        self.keep(whole, parts).await.map(drop)
    }

    /// Says everything that is wrong, and gives every text the form in which it is kept.
    fn check_positions(&self, wanted: &mut Positions, actor: &Actor) -> Result<(), Halt> {
        let mut errors = Vec::new();
        let present = wanted.present.iter().filter_map(OrNothing::this);
        for one in present.filter(|one| one.to.is_some()) {
            errors.push(wrong(one, "to", "must be left out where they work now"));
        }
        for one in wanted.earlier.iter().filter(|one| one.at.is_none()) {
            errors.push(wrong(one, "company", "must say which company it was"));
        }
        // Somebody on the other side of the world is a day ahead.
        let today = self.now().date();
        let latest = today.next_day().unwrap_or(today);
        for one in wanted.all_mut() {
            one.role = one.role.take().map(|role| role.trim().to_owned());
            one.role = one.role.take().filter(|role| !role.is_empty());
            let role = one.role.as_deref().unwrap_or_default();
            if role.chars().count() > NAME_LENGTH {
                let message = format!("must be at most {NAME_LENGTH} characters");
                errors.push(wrong(one, "role", &message));
            }
            for (member, day) in [("from", one.from), ("to", one.to)] {
                if day.is_some_and(|day| day > latest) {
                    errors.push(wrong(one, member, "must not be in the future"));
                }
            }
            if let (Some(from), Some(to)) = (one.from, one.to)
                && from > to
            {
                errors.push(wrong(one, "to", "must not be before the first day"));
            }
            if one.at.is_none() && one.role.is_none() && one.from.is_some() {
                errors.push(wrong(one, "from", "needs a company or a role"));
            }
            let Some(At::Named { site, name }) = &one.at else {
                continue;
            };
            let company = FindOrCreateCompany {
                project: self.project,
                site: site.clone(),
                name: name.clone(),
                source: typed_by(actor, self.now()),
                actor: actor.clone(),
            };
            match company.check() {
                Ok(given) => {
                    let site = given.site.as_ref().map(CompanyDomain::as_str);
                    let site = site.map(str::to_owned);
                    let name = given.name;
                    one.at = Some(At::Named { site, name });
                }
                Err(problem) => {
                    let why = problem.errors.iter();
                    errors.extend(why.map(|why| {
                        let member = format!("company.{}", why.path);
                        wrong(one, &member, &why.message)
                    }));
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(check_details(errors).into())
        }
    }

    /// The companies of these positions. One the project does not have is made, and an id it does not have is refused.
    async fn companies_of(
        &self,
        wanted: &Positions,
        example: bool,
        actor: &Actor,
    ) -> Result<BTreeMap<At, company::Model>, Halt> {
        let ids = wanted.all().filter_map(|one| match one.at {
            Some(At::Known(id)) => Some(id),
            _ => None,
        });
        let known = self.companies_by_id(ids.collect()).await?;
        let mut companies: BTreeMap<At, company::Model> = BTreeMap::new();
        let mut errors = Vec::new();
        // In one order, so that two at once never wait for each other.
        let mut in_order: Vec<&Position> = wanted.all().collect();
        in_order.sort_by(|one, other| one.at.cmp(&other.at));
        for one in in_order {
            let Some(at) = &one.at else {
                continue;
            };
            if companies.contains_key(at) {
                continue;
            }
            let (site, name) = match at {
                At::Known(_) => (None, None),
                At::Named { site, name } => (site.as_deref(), name.as_deref()),
            };
            let meant = Meant {
                site,
                name,
                example,
                // One that is chosen by its id was there before.
                stands_alone: matches!(at, At::Named { .. }),
            };
            let found = match at {
                At::Known(id) => known.get(id).map(|company| (company.clone(), false)),
                At::Named { .. } => Some(self.company(meant).await?),
            };
            if let Some((company, new_here)) = &found {
                let source = typed_by(actor, self.now());
                self.works_at(company, *new_here, meant, &source, actor)
                    .await?;
            }
            let company = found.map(|(company, _)| company);
            match company {
                Some(company) => drop(companies.insert(at.clone(), company)),
                None => errors.push(wrong(
                    one,
                    "company.id",
                    "must be a company of this project",
                )),
            }
        }
        if errors.is_empty() {
            Ok(companies)
        } else {
            Err(check_details(errors).into())
        }
    }

    fn a_position(
        &self,
        contact: Uuid,
        company: Uuid,
        position: &Position,
        actor: &Actor,
    ) -> position::Model {
        position::Model {
            workspace_id: self.workspace(),
            id: self.cx.ids().next(),
            project_id: self.project.uuid(),
            contact_id: contact,
            company_id: company,
            role: position.role.clone(),
            from_day: position.from,
            to_day: position.to,
            written_by: By(actor.clone()),
            written_at: self.now(),
        }
    }

    async fn earlier_positions(&self, whole: &Whole) -> Result<Vec<position::Model>, DbErr> {
        position::Entity::find()
            .filter(C::WorkspaceId.eq(self.workspace()))
            .filter(C::ProjectId.eq(self.project.uuid()))
            .filter(C::ContactId.is_in(whole.ids()))
            .order_by_asc(C::Id)
            .all(self.txn.conn())
            .await
    }

    /// Leaves somebody exactly these earlier positions, and says whether they had others. One that stays keeps its row, and
    /// one that somebody who was two people has twice keeps both: each is of one of the two when they are parted again.
    async fn write_earlier(
        &self,
        mut goes: Vec<position::Model>,
        wanted: Vec<position::Model>,
    ) -> Result<bool, DbErr> {
        let mut comes: Vec<position::Model> = Vec::new();
        let mut stay: Vec<position::Model> = Vec::new();
        for one in wanted {
            let is_this = |row: &position::Model| told(row) == told(&one);
            if comes.iter().chain(&stay).any(is_this) {
                continue;
            }
            let (same, others): (Vec<_>, Vec<_>) = goes.into_iter().partition(is_this);
            goes = others;
            if same.is_empty() {
                comes.push(one);
            } else {
                stay.extend(same);
            }
        }
        if goes.is_empty() && comes.is_empty() {
            return Ok(false);
        }
        if !goes.is_empty() {
            position::Entity::delete_many()
                .filter(C::WorkspaceId.eq(self.workspace()))
                .filter(C::Id.is_in(goes.iter().map(|row| row.id)))
                .exec(self.txn.conn())
                .await?;
        }
        if !comes.is_empty() {
            let rows = comes.into_iter();
            let rows = rows.map(|row| row.into_active_model().reset_all());
            position::Entity::insert_many(rows)
                .exec_without_returning(self.txn.conn())
                .await?;
        }
        Ok(true)
    }

    /// Writes where somebody works now, and says what changed.
    async fn write_present(
        &self,
        whole: &mut Whole,
        company: Option<&company::Model>,
        position: Option<&Position>,
        actor: &Actor,
    ) -> Result<Vec<ContactPart>, DbErr> {
        let name =
            company.and_then(|company| company.name.clone().or_else(|| company.site.clone()));
        let role = position.and_then(|position| position.role.clone());
        let said = vec![(COMPANY, name), (ROLE, role)];
        let mut parts = self.say_details(whole, said, actor).await?;
        let there = company.map(|company| company.id);
        let since = position.and_then(|position| position.from);
        let person = &mut whole.person;
        if (person.company_id, person.company_since) != (there, since) {
            (person.company_id, person.company_since) = (there, since);
            parts.push(ContactPart::Company);
        }
        Ok(parts)
    }

    /// Where somebody works and worked.
    pub(crate) async fn career_of(&self, whole: &Whole) -> Result<Career, DbErr> {
        let person = &whole.person;
        let ids = [person.contact_id].into();
        let role = self
            .known_facts(Subject::Person, &ids, Some(&[ROLE]))
            .await?;
        let role = role
            .first()
            .and_then(|fact: &fact::Model| fact.text.clone());
        let is_somewhere = whole.workplace.is_some() || role.is_some();
        let present = is_somewhere.then(|| Known {
            company: whole.workplace.clone(),
            role,
            from: person.company_since,
            to: None,
        });
        let mut rows = each_once(self.earlier_positions(whole).await?);
        rows.sort_by_key(|row| Reverse((row.to_day, row.from_day)));
        let companies = rows.iter().map(|row| row.company_id).collect();
        let companies = self.companies_by_id(companies).await?;
        let earlier = rows.into_iter().map(|row| Known {
            company: companies.get(&row.company_id).cloned(),
            role: row.role,
            from: row.from_day,
            to: row.to_day,
        });
        Ok(Career {
            present,
            earlier: earlier.collect(),
        })
    }
}

fn wrong(position: &Position, member: &str, message: &str) -> FieldProblem {
    FieldProblem {
        path: format!("{}.{member}", position.path),
        message: message.to_owned(),
    }
}
