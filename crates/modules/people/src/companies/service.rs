// SPDX-License-Identifier: Apache-2.0
//! What other modules ask about companies: `people.companies@1`.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::unanswered;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{
    Companies, FactId, FindOrCreateCompany, FoundCompany, PutCompanyFacts, ReadCompanies,
    ReadCompany,
};

use super::facts;
use crate::people::{Halt, People};
use crate::service::{begin, fields_of_others, people};

pub(crate) struct CompaniesService(pub(crate) ModuleContext);

#[async_trait]
impl Companies for CompaniesService {
    async fn find_or_create(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        wanted: FindOrCreateCompany,
    ) -> Answer<Result<FoundCompany, Problem>> {
        let people = people(&self.0, call, transaction, wanted.project)?;
        Halt::answer(people.find_or_create_company(&wanted).await)
    }

    async fn read(&self, call: &Call, wanted: ReadCompanies) -> Answer<Vec<ReadCompany>> {
        wanted.check()?;
        let txn = begin(&self.0, call).await?;
        let people = People {
            cx: &self.0,
            txn: &txn,
            project: wanted.project,
        };
        let known = people.read_with_facts(&wanted.companies, &wanted.facts);
        known.await.map_err(unanswered)
    }

    async fn put(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        put: PutCompanyFacts,
    ) -> Answer<Result<Vec<FactId>, Problem>> {
        let people = people(&self.0, call, transaction, put.project)?;
        let mut declared = facts::declared();
        declared.extend(fields_of_others(&self.0, call).await?);
        let facts = match put.check(&declared)? {
            Ok(facts) => facts,
            Err(problem) => return Ok(Err(problem)),
        };
        Halt::answer(people.put_company_facts(&put, facts).await)
    }
}
