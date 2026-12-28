// SPDX-License-Identifier: Apache-2.0
//! The companies of `people` in memory.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, TEST_NOW};
use time::Duration;

use super::noted::Noted;
use crate::{
    Companies, Company, CompanyId, FACTS_OF_ONE, FactId, FindOrCreateCompany, FoundCompany,
    GivenCompany, NewFact, PersonField, PutCompanyFacts, ReadCompanies, ReadCompany,
    company_not_found, is_same_tag, too_many_company_facts,
};

/// A company with the project it belongs to.
#[derive(Debug, Clone)]
struct Row {
    workspace: WorkspaceId,
    project: ProjectId,
    company: Company,
}

#[derive(Debug, Clone, Default)]
struct State {
    rows: Vec<Row>,
    noted: Noted,
    declared: Vec<PersonField>,
    /// How many ids were made.
    made: u64,
}

/// The companies without a database. A copy shares the same ones.
#[derive(Debug, Clone, Default)]
pub struct FakeCompanies(Arc<Mutex<State>>);

impl FakeCompanies {
    /// Declares fields, as a module does it. Without them nobody writes a fact.
    pub fn declare(&self, fields: impl IntoIterator<Item = PersonField>) {
        self.state().declared.extend(fields);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the companies. A refusal changes nothing, and neither does a transaction that is undone.
    fn change<T>(
        &self,
        transaction: &dyn Transaction,
        change: impl FnOnce(&mut State) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let mut state = self.state();
        let before = state.clone();
        let changed = change(&mut state);
        if changed.is_err() {
            *state = before;
            return changed;
        }
        let shared = self.clone();
        FakeTransaction::on_undo(transaction, move || *shared.state() = before);
        changed
    }
}

/// Whether this is the company that is wanted: the one with the site, or the one with the name when one of both has no site.
fn is_same(company: &Company, given: &GivenCompany) -> bool {
    if let (Some(known), Some(site)) = (&company.site, &given.site) {
        return known == site;
    }
    let names = company.name.as_deref().zip(given.name.as_deref());
    names.is_some_and(|(known, name)| is_same_tag(known, name))
}

impl State {
    fn next_id(&mut self) -> uuid::Uuid {
        self.made += 1;
        CountedIds::nth(0xC0_0000 + self.made)
    }

    /// The row of the company that is wanted: by its site, by its name without a site, by its name.
    fn find(
        &mut self,
        workspace: WorkspaceId,
        project: ProjectId,
        given: &GivenCompany,
    ) -> Option<&mut Company> {
        let rows = self.rows.iter_mut();
        let own = rows.filter(|row| row.workspace == workspace && row.project == project);
        let same = own.map(|row| &mut row.company);
        same.filter(|company| is_same(company, given))
            .min_by_key(|company| {
                let has_the_site = given.site.is_some() && company.site == given.site;
                (!has_the_site, company.site.is_some(), company.known_since)
            })
    }

    fn find_or_create(
        &mut self,
        workspace: WorkspaceId,
        project: ProjectId,
        given: GivenCompany,
    ) -> FoundCompany {
        let id = CompanyId(self.next_id());
        let known_since = TEST_NOW + Duration::seconds(i64::try_from(self.made).unwrap_or(0));
        if let Some(company) = self.find(workspace, project, &given) {
            company.site = company.site.take().or(given.site);
            company.name = company.name.take().or(given.name);
            if !company.sources.contains(&given.source) {
                company.sources.push(given.source);
                company.sources.sort_by_key(|source| source.at);
            }
            return FoundCompany {
                company: company.clone(),
                new_here: false,
            };
        }
        let company = Company {
            id,
            site: given.site,
            name: given.name,
            sources: vec![given.source],
            known_since,
        };
        self.rows.push(Row {
            workspace,
            project,
            company: company.clone(),
        });
        FoundCompany {
            company,
            new_here: true,
        }
    }

    fn read(&self, workspace: WorkspaceId, wanted: &ReadCompanies) -> Vec<ReadCompany> {
        let found = wanted.companies.iter().filter_map(|asked| {
            let company = self.company(workspace, wanted.project, *asked)?.clone();
            let facts = self
                .noted
                .of((workspace, wanted.project, asked.0), TEST_NOW);
            let facts = facts.into_iter();
            let facts = facts.filter(|one| wanted.facts.contains(&one.fact.name));
            Some(ReadCompany {
                asked: *asked,
                company,
                facts: facts.collect(),
            })
        });
        found.collect()
    }

    fn company(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        id: CompanyId,
    ) -> Option<&Company> {
        let mut rows = self.rows.iter();
        let found = rows.find(|row| {
            row.workspace == workspace && row.project == project && row.company.id == id
        });
        found.map(|row| &row.company)
    }

    fn put(
        &mut self,
        workspace: WorkspaceId,
        put: &PutCompanyFacts,
        facts: Vec<NewFact>,
    ) -> Result<Vec<FactId>, Problem> {
        self.company(workspace, put.project, put.company)
            .ok_or_else(company_not_found)?;
        let place = (workspace, put.project, put.company.0);
        let before = self.noted.count(place);
        let mut ids = Vec::new();
        for fact in facts {
            let new_id = FactId(self.next_id());
            ids.push(self.noted.put(place, fact, new_id));
        }
        let after = self.noted.count(place);
        if after > FACTS_OF_ONE && after > before {
            return Err(too_many_company_facts());
        }
        Ok(ids)
    }
}

#[async_trait]
impl Companies for FakeCompanies {
    async fn find_or_create(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        wanted: FindOrCreateCompany,
    ) -> Answer<Result<FoundCompany, Problem>> {
        let workspace = call.scope()?.workspace();
        let given = match wanted.check() {
            Ok(given) => given,
            Err(problem) => return Ok(Err(problem)),
        };
        Ok(self.change(transaction, |state| {
            Ok(state.find_or_create(workspace, wanted.project, given))
        }))
    }

    async fn read(&self, call: &Call, wanted: ReadCompanies) -> Answer<Vec<ReadCompany>> {
        wanted.check()?;
        Ok(self.state().read(call.scope()?.workspace(), &wanted))
    }

    async fn put(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        put: PutCompanyFacts,
    ) -> Answer<Result<Vec<FactId>, Problem>> {
        let workspace = call.scope()?.workspace();
        let declared = self.state().declared.clone();
        let facts = match put.check(&declared)? {
            Ok(facts) => facts,
            Err(problem) => return Ok(Err(problem)),
        };
        Ok(self.change(transaction, |state| state.put(workspace, &put, facts)))
    }
}
