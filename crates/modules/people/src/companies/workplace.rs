// SPDX-License-Identifier: Apache-2.0
//! Where somebody works: the company they name, or the one whose site is behind their address.

use ever_pinler_core::actor::Actor;
use ever_pinler_db::DbErr;
use ever_pinler_people_api::{
    AllowsMail, Basis, CompanyDomain, ContactPart, FindOrCreateCompany, Source,
};
use sea_orm::entity::prelude::*;

use super::words::{at_or_above, can_be_one};
use super::{Meant, mailboxes};
use crate::people::{Halt, People};
use crate::tables::{company, person};

/// Who a person whose workplace is looked for is, and where they come from.
#[derive(Clone, Copy)]
pub(crate) struct NewPlace<'a> {
    /// Which parts of them changed. Only a new name of a company or a new address says something about where they work.
    pub(crate) parts: &'a [ContactPart],
    /// Whether the project did not know them before.
    pub(crate) is_new: bool,
    pub(crate) source: &'a Source,
    pub(crate) by: &'a Actor,
}

impl People<'_> {
    /// Finds out where somebody works after they changed, and writes it on their row.
    pub(crate) async fn find_workplace(
        &self,
        person: &mut person::Model,
        new: NewPlace<'_>,
    ) -> Result<(), Halt> {
        let says_where = new.parts.contains(&ContactPart::Company);
        let moved = new.is_new || new.parts.contains(&ContactPart::Address);
        if !moved && !says_where {
            return Ok(());
        }
        // Another address moves nobody away from the company they said.
        if !new.is_new && !says_where && person.company.is_some() && person.company_id.is_some() {
            return Ok(());
        }
        // Somebody took the name of the company away. That their address is there says no more than before.
        let is_taken_away = !moved && person.company.is_none();
        let site = self.site_of_company(person, new);
        let site = site.as_ref().map(CompanyDomain::as_str);
        let meant = Meant {
            site,
            name: person.company.as_deref(),
            example: person.example,
            stands_alone: false,
        };
        let found = match (meant.name, site) {
            (Some(said), _) => Some(self.workplace_named(said, meant).await?),
            (None, Some(site)) if !is_taken_away => Some(self.workplace_at(site, meant).await?),
            (None, _) => None,
        };
        let company = found.as_ref().map(|(company, _)| company.id);
        if person.company_id != company {
            person.company_id = company;
            person.company_since = None;
        }
        let Some((company, new_here)) = found else {
            return Ok(());
        };
        self.works_at(&company, new_here, meant, new.source, new.by)
            .await?;
        Ok(())
    }

    /// Notes on the row of a company that somebody works there: where a new one comes from, and that one of somebody who is
    /// not made up is not made up either.
    pub(crate) async fn works_at(
        &self,
        company: &company::Model,
        new_here: bool,
        meant: Meant<'_>,
        source: &Source,
        by: &Actor,
    ) -> Result<(), DbErr> {
        if new_here {
            // What a place says about writing to somebody says nothing about a company. And the place itself can say who
            // it was, long after they are erased.
            let source = Source {
                place: String::new(),
                basis: Basis::None,
                allows_mail: AllowsMail::Unknown,
                ..source.clone()
            };
            self.note_place_of_company(company.id, &mut Vec::new(), &source, by)
                .await?;
        } else {
            self.means(company, meant).await?;
        }
        Ok(())
    }

    /// The site behind the address of somebody, when it can be the one of a company.
    fn site_of_company(&self, person: &person::Model, new: NewPlace<'_>) -> Option<CompanyDomain> {
        let site = person.address_site.clone()?;
        let wanted = FindOrCreateCompany {
            project: self.project,
            site: Some(site),
            name: None,
            source: new.source.clone(),
            actor: new.by.clone(),
        };
        let site = wanted.check().ok()?.site?;
        (!mailboxes::is_for_everybody(site.as_str())).then_some(site)
    }

    /// The company with the name somebody says they work at. Of several it is the one their address is at.
    async fn workplace_named(
        &self,
        said: &str,
        meant: Meant<'_>,
    ) -> Result<(company::Model, bool), Halt> {
        let site = meant.site;
        let named = self.companies_named(said).await?;
        let is_theirs = |one: &&company::Model| {
            let mut near = site.into_iter().flat_map(at_or_above);
            near.any(|near| one.site.as_deref() == Some(near))
        };
        let with_site = |one: &&company::Model| one.site.is_some();
        let known = named.iter().find(is_theirs);
        if let Some(known) = known.or_else(|| named.iter().find(with_site)) {
            return Ok((known.clone(), false));
        }
        let site = site.filter(|site| can_be_one(said, site));
        let mut nearest = site;
        for near in site.into_iter().flat_map(at_or_above) {
            if self.company_at(near).await?.is_some() {
                nearest = Some(near);
                break;
            }
        }
        let meant = Meant {
            site: nearest,
            ..meant
        };
        self.company(meant).await
    }

    /// The company whose site is behind an address, or the one above it: `eu.example.com` belongs to `example.com`.
    async fn workplace_at(
        &self,
        site: &str,
        meant: Meant<'_>,
    ) -> Result<(company::Model, bool), Halt> {
        for near in at_or_above(site) {
            if let Some(there) = self.company_at(near).await? {
                return Ok((there, false));
            }
        }
        self.company(meant).await
    }

    /// Notes about a company that is here already what follows from who means it: it is no example any more, or it stands
    /// alone from now on.
    pub(super) async fn means(
        &self,
        known: &company::Model,
        meant: Meant<'_>,
    ) -> Result<(), DbErr> {
        if meant.adds_nothing_to(known) {
            return Ok(());
        }
        let [example, stands_alone] = meant.counts();
        company::Entity::update_many()
            .col_expr(company::Column::Example, example)
            .col_expr(company::Column::StandsAlone, stands_alone)
            .filter(self.companies().add(company::Column::Id.eq(known.id)))
            .exec(self.txn.conn())
            .await
            .map(drop)
    }
}
