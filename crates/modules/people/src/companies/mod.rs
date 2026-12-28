// SPDX-License-Identifier: Apache-2.0
//! The companies of one project: found by their site or their name, and made when the project does not know them.
//!
//! One site is one company. A company without a site is kept by its name until somebody adds one. Whoever writes people
//! and companies in one transaction takes the people first.

pub(crate) mod change;
pub(crate) mod facts;
pub(crate) mod list;
mod mailboxes;
pub(crate) mod service;
pub(crate) mod words;
mod workplace;

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_audience_rule::compared;
use ever_pinler_db::DbErr;
use ever_pinler_people_api::{
    Company, CompanyDomain, CompanyId, FindOrCreateCompany, FoundCompany, company_not_found,
};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{ExprTrait as _, OnConflict};
use sea_orm::{Condition, IntoActiveModel as _, QueryOrder as _};

pub(crate) use self::workplace::NewPlace;
use crate::people::sources::known;
use crate::people::{Halt, People};
use crate::same::nightly;
use crate::tables::company::{self, Column as C};
use crate::tables::kinds::Subject;
use crate::tables::source;

/// How often a company is looked for again after somebody else made or changed it at the same moment.
const TRIES: usize = 3;

/// Which company somebody means, and why.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Meant<'a> {
    pub(crate) site: Option<&'a str>,
    pub(crate) name: Option<&'a str>,
    /// It is made up when nobody else asks for it.
    pub(crate) example: bool,
    /// It is here for its own sake: somebody added it, or another part asks for it.
    pub(crate) stands_alone: bool,
}

impl Meant<'_> {
    /// Whether a company that is here already is made up and stands alone just as before when it is meant like this too.
    const fn adds_nothing_to(self, known: &company::Model) -> bool {
        (self.example || !known.example) && (known.stands_alone || !self.stands_alone)
    }

    /// Whether it is made up and whether it stands alone from now on, whatever somebody else says of it at this moment.
    fn counts(self) -> [Expr; 2] {
        [
            Expr::col(C::Example).and(self.example),
            Expr::col(C::StandsAlone).or(self.stands_alone),
        ]
    }
}

/// A company with the places it comes from, the oldest first.
#[derive(Debug, Clone)]
pub(crate) struct WholeCompany {
    pub(crate) row: company::Model,
    pub(crate) places: Vec<source::Model>,
}

impl WholeCompany {
    /// The company as other modules see it.
    pub(crate) fn company(&self) -> Company {
        let site = self.row.site.as_deref();
        Company {
            id: CompanyId(self.row.id),
            site: site.and_then(|site| CompanyDomain::read(site).ok()),
            name: self.row.name.clone(),
            sources: self.places.iter().map(|one| known(one).source).collect(),
            known_since: self.row.created_at,
        }
    }
}

/// Everything a search looks through, in one text.
fn search_form(name: Option<&str>, site: Option<&str>) -> String {
    let parts: Vec<&str> = [name, site].into_iter().flatten().collect();
    compared(&parts.join(" "))
}

impl People<'_> {
    pub(crate) fn companies(&self) -> Condition {
        Condition::all()
            .add(C::WorkspaceId.eq(self.workspace()))
            .add(C::ProjectId.eq(self.project.uuid()))
    }

    /// The company another part means, made when the project does not know it.
    pub(crate) async fn find_or_create_company(
        &self,
        wanted: &FindOrCreateCompany,
    ) -> Result<FoundCompany, Halt> {
        let given = wanted.check()?;
        let site = given.site.as_ref().map(CompanyDomain::as_str);
        let meant = Meant {
            site,
            name: given.name.as_deref(),
            example: false,
            stands_alone: true,
        };
        let (found, new_here) = self.company(meant).await?;
        // It can go after it was found, when the only one who worked there is erased.
        let held = self.held_company(found.id).await?;
        let held = held.ok_or(Halt::Overtaken)?;
        let mut whole = self.whole_company(held).await?;
        let (id, places) = (whole.row.id, &mut whole.places);
        self.note_place_of_company(id, places, &given.source, &wanted.actor)
            .await?;
        let company = whole.company();
        Ok(FoundCompany { company, new_here })
    }

    /// The company with this site, or without a site the one of this name, and whether it had to be made. What it has stays,
    /// and what is empty is filled.
    pub(crate) async fn company(&self, meant: Meant<'_>) -> Result<(company::Model, bool), Halt> {
        for _ in 0..TRIES {
            if let Some(known) = self.known_company(meant.site, meant.name).await? {
                match self.complete(known, meant).await? {
                    Some(company) => return Ok((company, false)),
                    None => continue,
                }
            }
            let row = self.a_company(meant);
            // The first thing somebody adds can be a company. Before anything of it is taken, so nobody waits crosswise.
            nightly::ask_about(self.txn, self.txn.scope().workspace(), self.cx.now()).await?;
            if self.insert_company(&row).await? {
                return Ok((row, true));
            }
        }
        Err(Halt::Overtaken)
    }

    /// First the one with the site. Then the one of this name, and when a site is given only one that has none.
    async fn known_company(
        &self,
        site: Option<&str>,
        name: Option<&str>,
    ) -> Result<Option<company::Model>, DbErr> {
        if let Some(site) = site
            && let Some(there) = self.company_at(site).await?
        {
            return Ok(Some(there));
        }
        let Some(name) = name else {
            return Ok(None);
        };
        let named = self.companies_named(name).await?;
        let without_site = named.iter().position(|one| one.site.is_none());
        let place = match site {
            Some(_) => without_site,
            None => without_site.or(Some(0)),
        };
        Ok(place.and_then(|place| named.into_iter().nth(place)))
    }

    pub(crate) async fn company_at(&self, site: &str) -> Result<Option<company::Model>, DbErr> {
        company::Entity::find()
            .filter(self.companies().add(C::Site.eq(site)))
            .one(self.txn.conn())
            .await
    }

    /// Every company of this name, the one the project knew first at the beginning.
    async fn companies_named(&self, name: &str) -> Result<Vec<company::Model>, DbErr> {
        company::Entity::find()
            .filter(self.companies().add(C::Form.eq(compared(name))))
            .order_by_asc(C::CreatedAt)
            .order_by_asc(C::Id)
            .all(self.txn.conn())
            .await
    }

    /// Gives a company the site or the name it does not have yet, and counts it as no example and as one that stands alone
    /// when it is meant like that. Nothing when somebody else gave it a site or a name at the same moment.
    async fn complete(
        &self,
        known: company::Model,
        meant: Meant<'_>,
    ) -> Result<Option<company::Model>, DbErr> {
        let site = meant.site.filter(|_| known.site.is_none());
        let name = meant.name.filter(|_| known.name.is_none());
        if site.is_none() && name.is_none() && meant.adds_nothing_to(&known) {
            return Ok(Some(known));
        }
        let mut which = self.companies().add(C::Id.eq(known.id));
        let [example, stands_alone] = meant.counts();
        let mut change = company::Entity::update_many()
            .col_expr(C::Example, example)
            .col_expr(C::StandsAlone, stands_alone);
        if let Some(site) = site {
            which = which.add(C::Site.is_null());
            change = change.col_expr(C::Site, Expr::value(site));
        }
        if let Some(name) = name {
            which = which.add(C::Name.is_null());
            change = change
                .col_expr(C::Name, Expr::value(name))
                .col_expr(C::Form, Expr::value(compared(name)));
        }
        let form = search_form(
            name.or(known.name.as_deref()),
            site.or(known.site.as_deref()),
        );
        let changed = change
            .col_expr(C::SearchForm, Expr::value(form))
            .col_expr(C::UpdatedAt, Expr::value(self.now()))
            .filter(which)
            .exec_with_returning(self.txn.conn())
            .await?;
        Ok(changed.into_iter().next())
    }

    fn a_company(&self, meant: Meant<'_>) -> company::Model {
        let Meant { site, name, .. } = meant;
        let now = self.now();
        company::Model {
            workspace_id: self.workspace(),
            id: self.cx.ids().next(),
            project_id: self.project.uuid(),
            name: name.map(str::to_owned),
            form: name.map(compared),
            site: site.map(str::to_owned),
            country: None,
            size_from: None,
            size_to: None,
            belongs_to: None,
            example: meant.example,
            stands_alone: meant.stands_alone,
            search_form: search_form(name, site),
            created_at: now,
            updated_at: now,
        }
    }

    /// Adds a company when the project has none with its site, or of its name without a site, and says whether it did.
    async fn insert_company(&self, row: &company::Model) -> Result<bool, DbErr> {
        let once = OnConflict::new().do_nothing().to_owned();
        let added = company::Entity::insert(row.clone().into_active_model().reset_all())
            .on_conflict(once)
            .exec_without_returning(self.txn.conn())
            .await?;
        Ok(added == 1)
    }

    /// Takes the row of a company for the rest of the transaction and gives it as it is now.
    pub(crate) async fn hold_company(&self, id: CompanyId) -> Result<company::Model, Halt> {
        let held = self.held_company(id.uuid()).await?;
        held.ok_or_else(|| company_not_found().into())
    }

    /// The same, and nothing when the project does not know it.
    pub(crate) async fn held_company(&self, id: Uuid) -> Result<Option<company::Model>, DbErr> {
        let held = company::Entity::update_many()
            .col_expr(C::UpdatedAt, Expr::col(C::UpdatedAt))
            .filter(self.companies().add(C::Id.eq(id)))
            .exec_with_returning(self.txn.conn())
            .await?;
        Ok(held.into_iter().next())
    }

    pub(crate) async fn write_company(&self, row: company::Model) -> Result<(), DbErr> {
        let row = row.into_active_model().reset_all();
        row.update(self.txn.conn()).await.map(drop)
    }

    /// These companies as their rows say it, each by its id.
    pub(crate) async fn companies_by_id(
        &self,
        ids: BTreeSet<Uuid>,
    ) -> Result<BTreeMap<Uuid, company::Model>, DbErr> {
        if ids.is_empty() {
            return Ok(BTreeMap::new());
        }
        let rows = company::Entity::find()
            .filter(self.companies().add(C::Id.is_in(ids)))
            .all(self.txn.conn())
            .await?;
        Ok(rows.into_iter().map(|row| (row.id, row)).collect())
    }

    async fn whole_company(&self, row: company::Model) -> Result<WholeCompany, DbErr> {
        let ids = BTreeSet::from([row.id]);
        let places = self.places_of_companies(&ids).await?;
        Ok(WholeCompany { row, places })
    }

    /// These companies, each by its id. One the project does not know is left out.
    pub(crate) async fn read_companies(
        &self,
        ids: &BTreeSet<Uuid>,
    ) -> Result<BTreeMap<Uuid, WholeCompany>, DbErr> {
        let rows = self.companies_by_id(ids.clone()).await?;
        let places = self.places_of_companies(ids).await?;
        let wholes = rows.into_iter().map(|(id, row)| {
            let own = places.iter().filter(|one| one.subject_id == id);
            let places = own.cloned().collect();
            (id, WholeCompany { row, places })
        });
        Ok(wholes.collect())
    }

    /// Where these companies come from, without what was struck, the oldest first.
    pub(crate) async fn places_of_companies(
        &self,
        ids: &BTreeSet<Uuid>,
    ) -> Result<Vec<source::Model>, DbErr> {
        source::Entity::find()
            .filter(source::Column::WorkspaceId.eq(self.workspace()))
            .filter(source::Column::ProjectId.eq(self.project.uuid()))
            .filter(source::Column::Subject.eq(Subject::Company))
            .filter(source::Column::SubjectId.is_in(ids.iter().copied()))
            .filter(source::Column::StruckAt.is_null())
            .order_by_asc(source::Column::ReadAt)
            .order_by_asc(source::Column::Id)
            .all(self.txn.conn())
            .await
    }
}
