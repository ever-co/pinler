// SPDX-License-Identifier: Apache-2.0
//! Where people work: what the project knows about it follows from what they said and from their address.

use std::collections::BTreeSet;

use ever_pinler_core::contract::Failure;
use ever_pinler_core::name::DeclName;
use ever_pinler_people_api::{
    CompanyId, FactValue, FindOrCreateCompany, FoundCompany, NewFact, PutCompanyFacts, PutFacts,
    ReadCompanies, WrittenAddress, too_many_company_facts,
};

use super::*;
use crate::companies::facts::TECHNOLOGY;
use crate::tables::company;

impl ModuleBench {
    pub(super) async fn company(
        &self,
        project: ProjectId,
        site: Option<&str>,
        name: &str,
    ) -> FoundCompany {
        let [acme, _] = two_workspaces();
        let wanted = FindOrCreateCompany {
            project,
            site: site.map(str::to_owned),
            name: (!name.is_empty()).then(|| name.to_owned()),
            source: typed(),
            actor: Actor::LocalOwner,
        };
        let txn = self.begin(acme.id).await;
        let companies = self.companies();
        let found = companies
            .find_or_create(&call_in(&acme), &txn, wanted)
            .await;
        self.keep(txn).await;
        found.expect("an answer").expect("a company")
    }

    /// The companies of a project, the oldest first.
    pub(super) async fn companies_of(&self, project: ProjectId) -> Vec<company::Model> {
        let [acme, _] = two_workspaces();
        let txn = self.begin(acme.id).await;
        let companies = company::Entity::find()
            .filter(company::Column::ProjectId.eq(project.uuid()))
            .order_by_asc(company::Column::CreatedAt)
            .order_by_asc(company::Column::Id)
            .all(txn.conn());
        let companies = companies.await.expect("companies");
        self.undo(txn).await;
        companies
    }

    /// The company somebody works at.
    pub(super) async fn workplace(&self, project: ProjectId, contact: ContactId) -> Option<Uuid> {
        let [acme, _] = two_workspaces();
        let cx = self.host.context(&PeopleModule);
        let txn = self.begin(acme.id).await;
        let people = People {
            cx: &cx,
            txn: &txn,
            project,
        };
        let one = people.one(contact).await.expect("a person");
        self.undo(txn).await;
        one.person.company_id
    }

    /// Adds somebody with this address who names this company or none, and says where they work.
    pub(super) async fn worker(
        &self,
        project: ProjectId,
        address: &str,
        says: Option<&str>,
    ) -> (ContactId, Option<Uuid>) {
        let mut wanted = with_address(project, address);
        wanted.profile.company = says.map(str::to_owned);
        let person = self.person(wanted).await.expect("a person").contact.id;
        self.host.clock().advance(Duration::SECOND);
        (person, self.workplace(project, person).await)
    }

    pub(super) async fn changed(&self, project: ProjectId, contact: ContactId, changes: Profile) {
        let [acme, _] = two_workspaces();
        let update = UpdateContact {
            project,
            contact,
            changes,
            address: None,
            source: None,
            actor: Actor::LocalOwner,
        };
        let txn = self.begin(acme.id).await;
        let updated = self.people().update(&call_in(&acme), &txn, update).await;
        self.keep(txn).await;
        updated.expect("an answer").expect("a person");
    }

    pub(super) async fn note_about(
        &self,
        project: ProjectId,
        company: CompanyId,
        facts: Vec<NewFact>,
    ) -> Result<Vec<FactId>, Problem> {
        let [acme, _] = two_workspaces();
        let put = PutCompanyFacts {
            project,
            company,
            facts,
            actor: Actor::LocalOwner,
        };
        let txn = self.begin(acme.id).await;
        let put = self.companies().put(&call_in(&acme), &txn, put).await;
        self.keep(txn).await;
        put.expect("an answer")
    }
}

pub(super) fn a_fact(name: &'static str, value: &str) -> NewFact {
    NewFact {
        name: DeclName::from_static(name),
        value: FactValue::Text(value.to_owned()),
        about: None,
        source: typed(),
        observed_at: TEST_NOW,
        ends_at: None,
    }
}

pub(super) fn who_works_at(name: &str) -> Profile {
    Profile {
        company: Some(name.to_owned()),
        ..Profile::default()
    }
}

#[tokio::test]
async fn ten_addresses_of_one_site_are_one_company_and_a_free_mailbox_is_none() {
    let bench = Arc::new(ModuleBench::new(Role::Runtime).await);
    let (boats, tools) = (a_project(), a_project());
    let calls = (0..10).map(|one| {
        let bench = Arc::clone(&bench);
        let at = if one % 3 == 0 { "eu." } else { "" };
        let wanted = with_address(boats, &format!("person{one}@{at}birch.example.com"));
        tokio::spawn(async move { bench.person(wanted).await })
    });
    // The first one is there before the others come at once, so all of them find the site above theirs.
    bench.worker(boats, "ada@birch.example.com", None).await;
    let mut people = Vec::new();
    for call in calls.collect::<Vec<_>>() {
        people.push(call.await.expect("it ended").expect("a person").contact.id);
    }
    let companies = bench.companies_of(boats).await;
    assert_eq!(companies.len(), 1);
    assert_eq!(companies[0].site.as_deref(), Some("birch.example.com"));
    assert_eq!(companies[0].name, None);
    for person in people {
        let workplace = bench.workplace(boats, person).await;
        assert_eq!(workplace, Some(companies[0].id));
    }

    for address in ["ada@gmail.com", "mia@gmx.de", "tom@proton.me"] {
        let (_, workplace) = bench.worker(boats, address, None).await;
        assert_eq!(workplace, None, "{address}");
    }
    assert_eq!(bench.companies_of(boats).await.len(), 1);

    // The other project has a company of its own, and nothing about it says that another one is there.
    let (_, there) = bench.worker(tools, "ada@birch.example.com", None).await;
    let theirs = bench.companies_of(tools).await;
    assert_eq!(theirs.len(), 1);
    assert_eq!(there, Some(theirs[0].id));
    assert_ne!(theirs[0].id, companies[0].id);
}

#[tokio::test]
async fn somebody_works_at_the_company_they_name() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    // The name and the site have a word in common, so both are one company.
    let (ada, birch) = bench
        .worker(boats, "ada@birch.example.com", Some("Birch Boats"))
        .await;
    let (_, same) = bench
        .worker(boats, "ines@gmail.com", Some("birch  BOATS"))
        .await;
    assert_eq!(same, birch);
    // Somebody with a site of their own works there too. The site stays out of it.
    let (_, same) = bench
        .worker(boats, "mia@mia-writes.example", Some("Birch Boats"))
        .await;
    assert_eq!(same, birch);
    let (tom, cedar) = bench
        .worker(boats, "tom@tom-writes.example", Some("Cedar Tools"))
        .await;
    let known = bench.companies_of(boats).await;
    let known: Vec<_> = known
        .iter()
        .map(|one| (Some(one.id), one.name.as_deref(), one.site.as_deref()))
        .collect();
    assert_eq!(
        known,
        [
            (birch, Some("Birch Boats"), Some("birch.example.com")),
            (cedar, Some("Cedar Tools"), None),
        ]
    );
    // The first one with an address there brings the site.
    let (_, same) = bench
        .worker(boats, "leo@cedar.example.com", Some("Cedar Tools"))
        .await;
    assert_eq!(same, cedar);
    let site = bench.company(boats, Some("cedar.example.com"), "").await;
    assert_eq!(Some(site.company.id.uuid()), cedar);

    bench.changed(boats, tom, who_works_at("Birch Boats")).await;
    assert_eq!(bench.workplace(boats, tom).await, birch);
    bench.changed(boats, tom, who_works_at("")).await;
    assert_eq!(bench.workplace(boats, tom).await, None);
    bench.changed(boats, ada, who_works_at("")).await;
    let gone = bench.workplace(boats, ada).await;
    assert_eq!(
        gone, None,
        "somebody took it away, so the address says nothing"
    );

    // Nobody says where she works any more, so another address does.
    let [acme, _] = two_workspaces();
    let moves = UpdateContact {
        project: boats,
        contact: ada,
        changes: Profile::default(),
        address: Some(WrittenAddress("ada@cedar.example.com".to_owned())),
        source: Some(typed()),
        actor: Actor::LocalOwner,
    };
    let txn = bench.begin(acme.id).await;
    let updated = bench.people().update(&call_in(&acme), &txn, moves).await;
    updated.expect("an answer").expect("a person");
    bench.keep(txn).await;
    assert_eq!(bench.workplace(boats, ada).await, cedar);

    // A part that writes the detail as a fact says the same as a form, when it saw it after somebody took it away.
    bench.host.clock().advance(Duration::HOUR);
    let mut works = a_fact("people.company", "Cedar Tools");
    works.observed_at = TEST_NOW + Duration::HOUR;
    let put = PutFacts {
        project: boats,
        contact: tom,
        facts: vec![works],
        actor: Actor::LocalOwner,
    };
    let txn = bench.begin(acme.id).await;
    let written = bench.facts().put(&call_in(&acme), &txn, put).await;
    written.expect("an answer").expect("a fact");
    bench.keep(txn).await;
    assert_eq!(bench.workplace(boats, tom).await, cedar);
}

#[tokio::test]
async fn what_a_company_is_and_uses_are_facts_about_it() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let site = Some("birch.example.com");
    let birch = bench.company(boats, site, "Birch Boats").await.company.id;
    let facts = vec![
        a_fact("people.company-country", " PT "),
        a_fact("people.company-size", "11 - 50"),
        a_fact("people.company-technology", "PostgreSQL"),
    ];
    let put = bench.note_about(boats, birch, facts).await.expect("facts");
    let again = vec![a_fact("people.company-technology", "postgresql")];
    let again = bench.note_about(boats, birch, again).await;
    assert_eq!(again.expect("a fact"), put[2..], "it is one technology");
    let row = bench.companies_of(boats).await.remove(0);
    let copies = (row.country.as_deref(), row.size_from, row.size_to);
    assert_eq!(copies, (Some("PT"), Some(11), Some(50)));

    let mut ends = a_fact("people.company-size", "1000+");
    ends.ends_at = Some(TEST_NOW);
    let wrong = vec![
        a_fact("people.company-country", "Portugal"),
        a_fact("people.company-size", "a few"),
        a_fact("people.company-technology", " "),
        ends,
    ];
    let refused = bench.note_about(boats, birch, wrong).await;
    let refused = refused.expect_err("four that are wrong");
    let paths: Vec<&str> = refused.errors.iter().map(|one| one.path.as_str()).collect();
    let expected = [
        "facts.0.value",
        "facts.1.value",
        "facts.2.value",
        "facts.3.ends_at",
    ];
    assert_eq!(paths, expected);
    assert_eq!(bench.companies_of(boats).await, [row], "none was written");
    // What describes a person is no fact about a company.
    let role = vec![a_fact("people.role", "Buyer")];
    let refused = bench.note_about(boats, birch, role).await;
    assert_eq!(
        refused.expect_err("no such field").errors[0].path,
        "facts.0.name"
    );

    let many: Vec<NewFact> = (0..200)
        .map(|one| a_fact("people.company-technology", &format!("tool {one}")))
        .collect();
    let mut last = None;
    for some in many.chunks(50) {
        last = Some(bench.note_about(boats, birch, some.to_vec()).await);
    }
    assert_eq!(last, Some(Err(too_many_company_facts())));
    let [acme, _] = two_workspaces();
    let cx = bench.host.context(&PeopleModule);
    let txn = bench.begin(acme.id).await;
    let people = People {
        cx: &cx,
        txn: &txn,
        project: boats,
    };
    let known = people.read_with_facts(&[birch], &[TECHNOLOGY]).await;
    let known = known.expect("an answer").remove(0).facts;
    let texts = known.iter().filter_map(|one| match &one.fact.value {
        FactValue::Text(text) => Some(text),
        _ => None,
    });
    let texts: BTreeSet<&String> = texts.collect();
    assert_eq!((known.len(), texts.len()), (151, 151));
}

/// What another part asks for is no example any more, whoever made it up.
#[tokio::test]
async fn a_company_somebody_asks_for_is_not_made_up() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    bench.worker(boats, "ada@birch.example.com", None).await;
    let txn = bench.begin(acme.id).await;
    company::Entity::update_many()
        .col_expr(company::Column::Example, Expr::value(true))
        .filter(company::Column::ProjectId.eq(boats.uuid()))
        .exec(txn.conn())
        .await
        .expect("an example");
    bench.keep(txn).await;
    let made = bench.companies_of(boats).await;
    assert_eq!((made[0].example, made[0].stands_alone), (true, false));
    let site = Some("birch.example.com");
    let found = bench.company(boats, site, "").await.company.id.uuid();
    assert_eq!(found, made[0].id);
    let now = bench.companies_of(boats).await;
    assert_eq!((now[0].example, now[0].stands_alone), (false, true));
}

/// Whoever comes second reads again what the first one wrote, and nobody sees a broken rule of a table.
#[tokio::test]
async fn two_who_give_one_site_at_once_do_not_both_get_it() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    bench.company(boats, None, "Birch Boats").await;
    let wanted = |name: Option<&str>| FindOrCreateCompany {
        project: boats,
        site: Some("birch.example.com".to_owned()),
        name: name.map(str::to_owned),
        source: typed(),
        actor: Actor::LocalOwner,
    };
    let (call, companies) = (call_in(&acme), bench.companies());
    let first = bench.begin(acme.id).await;
    let made = companies.find_or_create(&call, &first, wanted(None)).await;
    assert!(made.expect("an answer").expect("a company").new_here);
    let second = bench.begin(acme.id).await;
    let overtaken = {
        let late = companies.find_or_create(&call, &second, wanted(Some("Birch Boats")));
        tokio::pin!(late);
        let too_early = timeout(Wait::from_millis(300), &mut late).await;
        too_early.expect_err("it waits for the first one");
        bench.keep(first).await;
        late.await.expect_err("somebody else was first")
    };
    assert!(matches!(overtaken.kind, Failure::Retry), "{overtaken:?}");
    bench.undo(second).await;
}

/// Another address is no word about where somebody works when they said it themselves.
#[tokio::test]
async fn a_new_address_moves_nobody_away_from_their_company() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let says = Some("Birch Boats");
    let (ada, birch) = bench.worker(boats, "ada@birch.example.com", says).await;
    let (ines, same) = bench.worker(boats, "ines@gmail.com", says).await;
    assert_eq!(same, birch);
    let (_, cedar) = bench.worker(boats, "mia@cedar.example.com", None).await;
    for (person, address) in [(ada, "ada@gmail.com"), (ines, "ines@cedar.example.com")] {
        bench.moved(boats, person, address).await;
        assert_eq!(bench.workplace(boats, person).await, birch, "{address}");
    }
    // Nobody said where Tom works, so his address does.
    let (tom, none) = bench.worker(boats, "tom@gmail.com", None).await;
    assert_eq!(none, None);
    bench.moved(boats, tom, "tom@cedar.example.com").await;
    assert_eq!(bench.workplace(boats, tom).await, cedar);
}

/// What a part reads about a company is what it may write again.
#[tokio::test]
async fn a_fact_that_was_read_can_be_written_back() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let birch = bench.company(boats, None, "Birch Boats").await.company.id;
    let uses = vec![
        a_fact("people.company-technology", "PostgreSQL"),
        a_fact("people.company-technology", "axum"),
    ];
    let put = bench.note_about(boats, birch, uses).await.expect("facts");
    let wanted = ReadCompanies {
        project: boats,
        companies: vec![birch],
        facts: vec![TECHNOLOGY],
    };
    let read = bench.companies().read(&call_in(&acme), wanted).await;
    let read = read.expect("an answer").remove(0).facts.into_iter();
    let read: Vec<NewFact> = read.map(|fact| fact.fact).collect();
    assert_eq!(read.len(), 2);
    let again = bench.note_about(boats, birch, read).await.expect("facts");
    let ids = |facts: Vec<FactId>| facts.iter().map(|id| id.uuid()).collect::<BTreeSet<_>>();
    assert_eq!(ids(again), ids(put));
}
