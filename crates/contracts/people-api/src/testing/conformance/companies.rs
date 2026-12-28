// SPDX-License-Identifier: Apache-2.0
//! Which company is meant, and what is known about it.

use std::slice::from_ref;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::TEST_NOW;
use time::Duration;

use super::super::typed;
use super::knowing::{CITY, SAID, SCORE, about, said, score};
use super::{Bench, Desk, page};
use crate::{
    AllowsMail, CompanyId, FACTS_OF_ONE, FactId, FindOrCreateCompany, FoundCompany, MAX_FACTS,
    MAX_IDS, NOT_ABOUT, NewFact, PutCompanyFacts, ReadCompanies, ReadCompany, SHARED_SITE,
    address_not_kept, company_not_found, too_many_company_facts,
};

const BIRCH: &str = "Birch Boats";

pub(super) fn wanted(
    project: ProjectId,
    site: Option<&str>,
    name: Option<&str>,
) -> FindOrCreateCompany {
    FindOrCreateCompany {
        project,
        site: site.map(str::to_owned),
        name: name.map(str::to_owned),
        source: typed(),
        actor: Actor::LocalOwner,
    }
}

impl<B: Bench> Desk<'_, B> {
    pub(super) async fn try_company(
        &self,
        wanted: FindOrCreateCompany,
    ) -> Result<FoundCompany, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let companies = &self.companies;
        let found = companies
            .find_or_create(&self.call, &transaction, wanted)
            .await;
        self.bench.keep(transaction).await;
        found.expect("an answer")
    }

    /// A company of the project of boats.
    async fn company(&self, site: Option<&str>, name: Option<&str>) -> FoundCompany {
        let wanted = wanted(self.boats, site, name);
        self.try_company(wanted).await.expect("a company")
    }

    pub(super) async fn companies(&self, companies: &[CompanyId]) -> Vec<ReadCompany> {
        let wanted = ReadCompanies {
            project: self.boats,
            companies: companies.to_vec(),
            facts: vec![SCORE, SAID, CITY],
        };
        let read = self.companies.read(&self.call, wanted).await;
        read.expect("an answer")
    }

    pub(super) async fn put_company(
        &self,
        company: CompanyId,
        facts: &[NewFact],
    ) -> Result<Vec<FactId>, Problem> {
        let put = self.facts_of_company(company, facts);
        self.write_company(put).await
    }

    /// The facts as the part that declares them writes them.
    fn facts_of_company(&self, company: CompanyId, facts: &[NewFact]) -> PutCompanyFacts {
        PutCompanyFacts {
            project: self.boats,
            company,
            facts: facts.to_vec(),
            actor: Actor::Module(ModuleId::from_static("scoring")),
        }
    }

    async fn write_company(&self, put: PutCompanyFacts) -> Result<Vec<FactId>, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let written = self.companies.put(&self.call, &transaction, put).await;
        self.bench.keep(transaction).await;
        written.expect("an answer")
    }
}

/// One site is one company of a project. One without a site is known by its name, until somebody names its site.
pub async fn finding_companies(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let site = Some("https://www.Birch.example.com/about");
    let first = desk.company(site, None).await;
    assert!(first.new_here);
    let mut by_page = wanted(desk.boats, Some("birch.example.com"), Some(BIRCH));
    by_page.source = page("magazine.example.com", AllowsMail::Unknown);
    by_page.source.at = TEST_NOW - Duration::DAY;
    let named = desk.try_company(by_page.clone()).await.expect("a company");
    assert_eq!(
        (named.company.id, named.new_here),
        (first.company.id, false)
    );
    let site = named.company.site.as_ref().expect("a site");
    assert_eq!(site.as_str(), "birch.example.com");
    assert_eq!(named.company.name.as_deref(), Some(BIRCH), "it was empty");
    let sources = [by_page.source.clone(), typed()];
    assert_eq!(named.company.sources, sources, "both, the older first");
    by_page.name = Some("Birch Shipyard".to_owned());
    let again = desk.try_company(by_page).await.expect("a company");
    assert_eq!(again, named, "what is known stays");

    let cedar = desk.company(None, Some("Cedar Tools")).await;
    assert!(cedar.new_here);
    let same = desk.company(None, Some(" cedar TOOLS")).await;
    assert_eq!((same.company.id, same.new_here), (cedar.company.id, false));
    let site = Some("cedar.example.com");
    let with_site = desk.company(site, Some("Cedar Tools")).await;
    assert_eq!(with_site.company.id, cedar.company.id, "it got its site");
    let by_site = desk.company(site, None).await;
    assert_eq!(by_site.company, with_site.company);
    let other = desk
        .company(Some("cedar.example.org"), Some("Cedar Tools"))
        .await;
    assert!(other.new_here, "another site is another company");
    let nameless = desk.company(None, Some("Cedar Tools")).await;
    assert_eq!(nameless.company.id, cedar.company.id, "the one known first");

    let there = wanted(desk.tools, Some("birch.example.com"), None);
    let there = desk.try_company(there).await.expect("a company");
    assert!(there.new_here && there.company.name.is_none());
    assert_ne!(there.company.id, first.company.id, "nothing in common");
    let refused = desk.try_company(wanted(desk.boats, None, None)).await;
    let refused = refused.expect_err("nothing to go by");
    assert_eq!(refused.errors[0].message, "Give a name or a site.");
    let of_many = Some("https://github.com/birch-boats");
    let refused = desk.try_company(wanted(desk.boats, of_many, Some(BIRCH)));
    let refused = refused.await.expect_err("a page beside many others");
    assert_eq!(refused.errors[0].message, SHARED_SITE);
    let mut read_there = wanted(desk.boats, None, Some("Birch, birch@example.com"));
    read_there.source = page("github.com", AllowsMail::Unknown);
    let refused = desk.try_company(read_there).await;
    assert_eq!(refused, Err(address_not_kept()), "an address as a name");

    let transaction = bench.begin(desk.acme.id).await;
    let oak = wanted(desk.boats, Some("oak.example.com"), None);
    let made = desk
        .companies
        .find_or_create(&desk.call, &transaction, oak.clone())
        .await;
    made.expect("an answer").expect("a company");
    bench.undo(transaction).await;
    let made = desk.try_company(oak).await.expect("a company");
    assert!(made.new_here, "it was undone");
}

/// Facts about a company follow the rules of facts about a person. Nobody else reads them.
pub async fn knowing_companies(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let birch = desk.company(Some("birch.example.com"), None).await.company;
    let cedar = desk.company(None, Some("Cedar Tools")).await.company;
    let facts = [score(40, 5), about(1, said("Rust")), about(2, said("SQL"))];
    let put = desk.put_company(birch.id, &facts).await.expect("facts");
    let late = [score(10, 6), about(1, said("Rust"))];
    let late = desk.put_company(birch.id, &late).await;
    assert_eq!(late, Ok(put[..2].to_vec()), "what stands there is newer");
    let nobody = CompanyId(uuid::Uuid::nil());
    let read = desk.companies(&[cedar.id, nobody, birch.id]).await;
    let asked: Vec<CompanyId> = read.iter().map(|one| one.asked).collect();
    assert_eq!(asked, [cedar.id, birch.id], "in their order");
    assert_eq!(read[0].facts, []);
    let mut known: Vec<NewFact> = read[1].facts.iter().map(|one| one.fact.clone()).collect();
    known.sort_by_key(|one| (one.name.to_string(), one.about));
    let [forty, rust, sql] = facts;
    assert_eq!(known, [rust, sql, forty]);
    assert_eq!(read[1].company, birch);

    let refused = desk.put_company(birch.id, &[score(101, 0)]).await;
    let refused = refused.expect_err("no such score");
    assert_eq!(refused.message, "Check the facts of this company.");
    let refused = desk.put_company(nobody, &[score(1, 0)]).await;
    assert_eq!(refused, Err(company_not_found()));
    let of_another = PutCompanyFacts {
        actor: Actor::Module(ModuleId::from_static("signals")),
        ..desk.facts_of_company(birch.id, &[score(1, 0)])
    };
    let refused = desk.write_company(of_another).await;
    let refused = refused.expect_err("not its field");
    let wrong = &refused.errors[0];
    let told = (&*wrong.path, &*wrong.message);
    assert_eq!(told, ("facts.0.name", "is not a fact any part declares"));
    let city = NewFact {
        name: CITY,
        ..said("Kiel")
    };
    let for_a_product = about(1, city.clone());
    let refused = desk.put_company(birch.id, &[city, for_a_product]).await;
    let refused = refused.expect_err("one city");
    let wrong = &refused.errors[0];
    assert_eq!(
        (&*wrong.path, &*wrong.message),
        ("facts.1.about", NOT_ABOUT)
    );
    let after = desk.companies(&[birch.id]).await.remove(0);
    let written = after.facts.len();
    assert_eq!(written, read[1].facts.len(), "none of them was written");

    let mut wanted = ReadCompanies {
        project: desk.boats,
        companies: vec![birch.id],
        facts: Vec::new(),
    };
    let read = desk.companies.read(&desk.call, wanted.clone()).await;
    let plain = ReadCompany {
        asked: birch.id,
        company: birch.clone(),
        facts: Vec::new(),
    };
    assert_eq!(read.expect("an answer"), from_ref(&plain));
    wanted.companies = vec![birch.id; MAX_IDS + 1];
    let read = desk.companies.read(&desk.call, wanted).await;
    assert_eq!(read.expect_err("too many").code, "too_many");
}

/// All facts of a call are written, or none, and a company keeps so many. What ended is no longer read.
pub async fn keeping_company_facts(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let birch = desk.company(Some("birch.example.com"), None).await.company;
    let known = async || {
        let read = desk.companies(&[birch.id]).await.remove(0);
        read.facts.len()
    };
    let put = PutCompanyFacts {
        project: desk.boats,
        company: birch.id,
        facts: vec![score(40, 1)],
        actor: Actor::Module(ModuleId::from_static("scoring")),
    };
    let transaction = bench.begin(desk.acme.id).await;
    let written = desk.companies.put(&desk.call, &transaction, put).await;
    written.expect("an answer").expect("a fact");
    bench.undo(transaction).await;
    assert_eq!(known().await, 0, "it was undone");

    let facts = [about(1, said("Rust")), about(1, score(101, 0))];
    let refused = desk.put_company(birch.id, &facts).await;
    let refused = refused.expect_err("no such score");
    assert_eq!(refused.errors[0].path, "facts.1.value");
    let read_there = NewFact {
        source: page("github.com", AllowsMail::Unknown),
        ..said("Write to birch@example.com")
    };
    let refused = desk.put_company(birch.id, &[score(1, 0), read_there]).await;
    assert_eq!(refused, Err(address_not_kept()));
    assert_eq!(known().await, 0, "none was written");

    let ended = NewFact {
        ends_at: Some(TEST_NOW - Duration::MINUTE),
        ..said("Closed for the winter")
    };
    let written = desk.put_company(birch.id, &[score(40, 1), ended]).await;
    assert_eq!(written.expect("two facts").len(), 2);
    assert_eq!(known().await, 1, "one ended");
    let more: Vec<NewFact> = (3..=FACTS_OF_ONE)
        .map(|product| about(product, score(1, 1)))
        .collect();
    for some in more.chunks(MAX_FACTS) {
        desk.put_company(birch.id, some).await.expect("facts");
    }
    let one_more = about(FACTS_OF_ONE + 1, score(1, 1));
    let refused = desk.put_company(birch.id, &[one_more]).await;
    assert_eq!(refused, Err(too_many_company_facts()));
    let newer = desk.put_company(birch.id, &[score(80, 0)]).await;
    assert!(newer.is_ok(), "a newer one still replaces");
}
