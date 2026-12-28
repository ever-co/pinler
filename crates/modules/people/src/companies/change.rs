// SPDX-License-Identifier: Apache-2.0
//! What somebody types about a company: its name, its site, its tags.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_audience_rule::compared;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_db::DbErr;
use ever_pinler_people_api::{
    ChangeTags, CompanyDomain, CompanyId, ContactId, FindOrCreateCompany, check_company,
    is_same_tag,
};
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _};

use super::facts::Typed;
use super::{Meant, search_form};
use crate::or_nothing::OrNothing;
use crate::people::{Halt, People, tag_form, typed_by};
use crate::tables::company::{self, Column as C};
use crate::tables::kinds::Subject;
use crate::tables::tag;

/// What somebody types about a company. What is left out stays, and an empty name or site clears it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CompanyChange {
    pub(crate) name: Option<String>,
    pub(crate) site: Option<String>,
    /// The company it belongs to, or nothing when it is one of its own.
    pub(crate) belongs_to: Option<OrNothing<Uuid>>,
    pub(crate) facts: Vec<Typed>,
    /// What it no longer uses, by name.
    pub(crate) takes_off: Vec<String>,
}

/// How many companies can be above one.
const MOST_ABOVE: usize = 10;

/// How many of the companies that belong to one are told with it.
const MOST_OWNED: u64 = 100;

fn check_owner(message: &str) -> Halt {
    let path = "belongsTo".to_owned();
    let message = message.to_owned();
    check_company(vec![FieldProblem { path, message }]).into()
}

fn site_taken(other: &company::Model) -> Halt {
    let name = other.name.as_deref().or(other.site.as_deref());
    let name = name.unwrap_or("Another company");
    let sentence = format!("{name} has this site here. Merge the two instead.");
    let problem = Problem::conflict("site_taken", sentence);
    problem.with("company", other.id.to_string()).into()
}

fn name_taken(other: &company::Model) -> Halt {
    let name = other.name.as_deref().unwrap_or("A company of this name");
    let sentence = format!("{name} is here already, without a site. Merge the two instead.");
    let problem = Problem::conflict("name_taken", sentence);
    problem.with("company", other.id.to_string()).into()
}

impl People<'_> {
    /// Writes what somebody types about a company, all of it or nothing.
    pub(crate) async fn change_company(
        &self,
        id: CompanyId,
        change: CompanyChange,
        actor: &Actor,
    ) -> Result<(), Halt> {
        if let Some(owner) = change.belongs_to.as_ref().and_then(OrNothing::this) {
            self.hold_above(id.uuid(), *owner).await?;
        }
        let mut row = self.hold_company(id).await?;
        let has_other_name = self
            .rename_company(&mut row, change.name, change.site, actor)
            .await?;
        let facts = self.say_about(&mut row, change.facts, &change.takes_off, actor);
        let has_other_facts = facts.await?;
        let has_other_owner = match &change.belongs_to {
            None => false,
            Some(owner) => self.give_owner(&mut row, owner.this().copied()).await?,
        };
        if has_other_name || has_other_facts || has_other_owner {
            row.updated_at = self.now();
            self.write_company(row).await?;
        }
        Ok(())
    }

    /// Gives a company another name or another site. It needs one of the two, and one site belongs to one company. It says
    /// whether they are other ones now.
    async fn rename_company(
        &self,
        row: &mut company::Model,
        name: Option<String>,
        site: Option<String>,
        actor: &Actor,
    ) -> Result<bool, Halt> {
        if name.is_none() && site.is_none() {
            return Ok(false);
        }
        let wanted = FindOrCreateCompany {
            project: self.project,
            site: site.or_else(|| row.site.clone()),
            name: name.or_else(|| row.name.clone()),
            source: typed_by(actor, self.now()),
            actor: actor.clone(),
        };
        let given = wanted.check()?;
        let site = given.site.as_ref().map(CompanyDomain::as_str);
        if row.site.as_deref() == site && row.name == given.name {
            return Ok(false);
        }
        if let Some(site) = site
            && let Some(other) = self.company_at(site).await?
            && other.id != row.id
        {
            return Err(site_taken(&other));
        }
        if let (None, Some(name)) = (site, given.name.as_deref()) {
            let named = self.companies_named(name).await?;
            let is_other = |other: &&company::Model| other.site.is_none() && other.id != row.id;
            if let Some(other) = named.iter().find(is_other) {
                return Err(name_taken(other));
            }
        }
        row.search_form = search_form(given.name.as_deref(), site);
        row.site = site.map(str::to_owned);
        row.form = given.name.as_deref().map(compared);
        row.name = given.name;
        // Somebody wrote this one down, so it stays also when nobody works there any more.
        row.stands_alone = true;
        Ok(true)
    }

    /// Takes a company and those that are to be above it, always in the order of their ids. So two companies never come to
    /// belong to each other at the same moment: whoever is second reads again what is above.
    async fn hold_above(&self, id: Uuid, owner: Uuid) -> Result<(), Halt> {
        let mut chain = BTreeSet::from([id]);
        let mut above = Some(owner);
        while let Some(next) = above
            && chain.len() <= MOST_ABOVE
            && chain.insert(next)
        {
            let found = self.companies_by_id(BTreeSet::from([next])).await?;
            above = found.get(&next).and_then(|company| company.belongs_to);
        }
        for company in chain {
            self.held_company(company).await?;
        }
        Ok(())
    }

    /// Writes down which company one belongs to, and says whether that is another one now.
    async fn give_owner(
        &self,
        row: &mut company::Model,
        owner: Option<Uuid>,
    ) -> Result<bool, Halt> {
        if row.belongs_to == owner {
            return Ok(false);
        }
        let meant = Meant {
            site: None,
            name: None,
            example: row.example,
            stands_alone: false,
        };
        let mut above = owner;
        for step in 0..MOST_ABOVE {
            let Some(id) = above else {
                row.belongs_to = owner;
                return Ok(true);
            };
            if id == row.id {
                return Err(check_owner("must not belong to this company itself"));
            }
            let found = self.companies_by_id(BTreeSet::from([id])).await?;
            let Some(found) = found.get(&id) else {
                if step == 0 {
                    return Err(check_owner("must be a company of this project"));
                }
                // One above it is gone, so nothing goes on from there.
                row.belongs_to = owner;
                return Ok(true);
            };
            if step == 0 {
                // One that is not made up belongs to no made-up one.
                self.means(found, meant).await?;
            }
            above = found.belongs_to;
        }
        Err(check_owner("must have fewer companies above it"))
    }

    /// The companies that belong to this one, in the order of the alphabet.
    pub(crate) async fn owned_by(&self, id: Uuid) -> Result<Vec<company::Model>, DbErr> {
        company::Entity::find()
            .filter(self.companies().add(C::BelongsTo.eq(id)))
            .order_by_asc(C::SearchForm)
            .order_by_asc(C::Id)
            .limit(MOST_OWNED)
            .all(self.txn.conn())
            .await
    }

    /// Gives a company exactly these tags, and takes every other one from it.
    pub(crate) async fn set_company_tags(
        &self,
        id: CompanyId,
        wanted: Vec<String>,
        actor: Actor,
    ) -> Result<(), Halt> {
        let change = ChangeTags {
            project: self.project,
            contacts: vec![ContactId(id.uuid())],
            add: wanted,
            take_off: Vec::new(),
            actor,
        };
        // One company is never too many of them.
        let given = change
            .check()
            .map_err(|error| DbErr::Custom(error.to_string()))?;
        let given = given
            .map_err(|wrong| Problem::invalid("Check the tags of this company.", wrong.errors))?;
        let mut row = self.hold_company(id).await?;
        let known = self.tags().await?;
        let mut has = self.tags_of_companies(&BTreeSet::from([row.id])).await?;
        let has: Vec<tag::Model> = has.remove(&row.id).unwrap_or_default();
        let is_new = |name: &&String| !has.iter().any(|tag| is_same_tag(&tag.name, name));
        let gets: Vec<&String> = given.add.iter().filter(is_new).collect();
        let stays = |tag: &&tag::Model| given.add.iter().any(|name| is_same_tag(name, &tag.name));
        let loses = has.iter().filter(|tag| !stays(tag));
        let loses: Vec<Uuid> = loses.map(|tag| tag.id).collect();
        if gets.is_empty() && loses.is_empty() {
            return Ok(());
        }
        let wanted = gets.iter().map(|name| (tag_form(name), *name)).collect();
        let known = self.with_tags(known, &wanted).await?;
        let mut pairs = Vec::new();
        for name in gets {
            let tag = known.iter().find(|tag| is_same_tag(&tag.name, name));
            pairs.push((row.id, tag.ok_or(Halt::Overtaken)?.id));
        }
        self.give_tags(Subject::Company, pairs).await?;
        self.take_tags(Subject::Company, &[row.id], loses).await?;
        row.updated_at = self.now();
        Ok(self.write_company(row).await?)
    }

    /// The tags of each of these companies, in the order of the alphabet.
    pub(crate) async fn tags_of_companies(
        &self,
        ids: &BTreeSet<Uuid>,
    ) -> Result<BTreeMap<Uuid, Vec<tag::Model>>, DbErr> {
        let given = self.tags_given(Subject::Company, ids).await?;
        let mut of_each: BTreeMap<Uuid, Vec<tag::Model>> = BTreeMap::new();
        for (company, tag) in given {
            of_each.entry(company).or_default().push(tag);
        }
        for tags in of_each.values_mut() {
            tags.sort_by(|one, other| one.form.cmp(&other.form));
        }
        Ok(of_each)
    }
}
