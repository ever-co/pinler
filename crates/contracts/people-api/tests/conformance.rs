// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_mail_api::Address;
use ever_pinler_people_api::testing::conformance::{self, Bench, fields};
use ever_pinler_people_api::testing::{FakeCompanies, FakePeople, made_up_people};
use ever_pinler_people_api::{
    AllowsMail, AskContacts, AskKnownBy, Basis, ChangeTags, Companies, CompanyId, Contact,
    ContactId, Contacts, ContactsAcross, EraseContact, Erased, FACTS_OF_ONE, FactId, Facts,
    FactsOfOne, FillRule, FindContact, FindOrCreate, FindOrCreateCompany, FoundCompany,
    FoundPerson, KnownBy, KnownIn, ListAcross, MergeContacts, NewFact, OneContact, OutreachProof,
    PersonAcross, PutCompanyFacts, PutFacts, ReadCompanies, ReadCompany, ReadContact, ReadContacts,
    ReadFacts, Source, SourceKind, StillNamed, TagsChanged, ToSend, UpdateContact, WhoIs,
    too_many_company_facts, too_many_facts,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{
    CountedIds, FakeTransaction, TEST_NOW, Transactions, call_in, two_workspaces,
};

/// The projects a bench makes first and second.
const FIRST: ProjectId = nth_project(0);
const SECOND: ProjectId = nth_project(1);

const fn nth_project(count: u64) -> ProjectId {
    ProjectId(CountedIds::nth(0x9A0_0000 + count))
}

/// Which question a careless implementation got wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    FindOrCreate,
    Find,
    Read,
    Update,
    Tag,
    Merge,
    ToSend,
    OutreachProof,
    KnownBy,
    KnownByHere,
    PutFacts,
    ReadFacts,
    List,
    Erase,
    FindOrCreateCompany,
    ReadCompanies,
    PutCompanyFacts,
}

const EVERY_METHOD: [Method; 17] = [
    Method::FindOrCreate,
    Method::Find,
    Method::Read,
    Method::Update,
    Method::Tag,
    Method::Merge,
    Method::ToSend,
    Method::OutreachProof,
    Method::KnownBy,
    Method::KnownByHere,
    Method::PutFacts,
    Method::ReadFacts,
    Method::List,
    Method::Erase,
    Method::FindOrCreateCompany,
    Method::ReadCompanies,
    Method::PutCompanyFacts,
];

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    SaysTheyAreKnown,
    GivesIdsWithATime,
    NeverWritesOver,
    AlwaysWritesOver,
    KeepsWhatIsUndone,
    KeepsAddressesOfCode,
    LetsTheErasedBack,
    ForgetsWhoHasTheAddress,
    ForgetsTheIdOfTheAddress,
    LetsEverySourceSpeak,
    LetsModulesActAlone,
    /// Shows the tags somebody has in the first project.
    SharesTags,
    /// Gives a tag in the first project too.
    TagsEverywhere,
    /// Shows the sources somebody has in the first project.
    SharesSources,
    ProvesByAnySource,
    CountsEverybody,
    GivesTagsToSome,
    AnswersWithTheOldId,
    LosesWhoWasMerged,
    HidesWhereItWasRead,
    TakesAnyNumber,
    ProvesWhatIsForbidden,
    ProvesWithoutAGround,
    /// Answers about the first workspace, whoever asks.
    MixesWorkspaces(Method),
    /// Answers about the first project, whichever is asked for.
    MixesProjects(Method),
    TakesWhatIsOlder,
    MixesWhatItIsAbout,
    KeepsWhatEnded,
    WritesSome,
    DropsUnknownFields,
    ShowsStrangers,
    LosesFactsOfMerged,
    TakesAnyNumberOfFacts,
    RefusesWhoHasMany,
    TakesFactsOfAnybody,
    TakesAnythingAbout,
    BeginsEachPageAnew,
    NamesOneProject,
    SearchesNothing,
    SearchesLetterByLetter,
    SearchesTheAddressOfToday,
    TakesAnyPage,
    ErasesEverywhere,
    ErasesFactsEverywhere,
    FollowsOneId,
    LetsTheErasedStay,
    SaysNobodyWasThere,
    SaysSomebodyWasThere,
    NamesCompaniesOfTheGone,
    RemembersFacts,
    AsksNobodyWhoAskedFor,
    ForgetsTheSite,
    TakesTheSiteOfMany,
    WritesOverTheName,
    SharesCompanies,
    ShowsEveryFact,
    /// Knows somebody by the address they have now, and by no one they had.
    KnowsTheAddressOfNow,
    /// Shows the addresses somebody has in the first project.
    SharesAddresses,
    LeavesOutStrangers,
    ForgetsWhomItJustMade,
}

struct People {
    inner: FakePeople,
    companies: FakeCompanies,
    fault: Fault,
    /// What was known about people, for [`Fault::RemembersFacts`].
    remembered: Mutex<Vec<FactsOfOne>>,
    /// Whether somebody was erased, for [`Fault::ErasesFactsEverywhere`].
    erased: AtomicBool,
}

impl People {
    /// Where a question comes from, or the workspace this fault takes for it.
    fn call(&self, method: Method, call: &Call) -> Call {
        if self.fault == Fault::MixesWorkspaces(method) {
            return call_in(&two_workspaces()[0]);
        }
        call.clone()
    }

    /// The same with the project.
    fn place(&self, method: Method, call: &Call, project: &mut ProjectId) -> Call {
        if self.fault == Fault::MixesProjects(method) {
            *project = FIRST;
        }
        self.call(method, call)
    }

    /// How many facts are known about somebody.
    async fn count(&self, call: &Call, project: ProjectId, contact: ContactId) -> usize {
        let wanted = ReadFacts {
            project,
            contacts: vec![contact],
            names: fields().into_iter().map(|one| one.name).collect(),
        };
        let known = Facts::read(&self.inner, call, wanted).await;
        let known = known.expect("an answer");
        known.iter().map(|one| one.facts.len()).sum()
    }

    /// The same person in the first project, when another one is asked.
    async fn in_first(
        &self,
        call: &Call,
        project: ProjectId,
        contact: ContactId,
    ) -> Option<Contact> {
        if project == FIRST {
            return None;
        }
        self.one(call, FIRST, contact).await
    }

    async fn one(&self, call: &Call, project: ProjectId, contact: ContactId) -> Option<Contact> {
        let wanted = ReadContacts {
            project,
            contacts: vec![contact],
        };
        let read = Contacts::read(&self.inner, call, wanted).await;
        let read = read.expect("an answer");
        read.into_iter().next().map(|one| one.contact)
    }

    /// What a careless implementation makes of who somebody is.
    async fn change_known(&self, call: &Call, asked: &AskKnownBy, known: &mut Vec<KnownBy>) {
        for (who, one) in asked.who.iter().zip(known.iter_mut()) {
            let is_asked = |id: ContactId| *who == WhoIs::Contact(id);
            match self.fault {
                Fault::KnowsTheAddressOfNow => one.addresses.truncate(1),
                Fault::LosesWhoWasMerged if !one.contact.is_some_and(is_asked) => {
                    *one = KnownBy::nobody(who);
                }
                Fault::SharesAddresses => {
                    let first = AskKnownBy {
                        project: FIRST,
                        who: one.contact.map(WhoIs::Contact).into_iter().collect(),
                    };
                    let there = self.inner.known_by(call, first).await;
                    let there = there.expect("an answer").into_iter();
                    let addresses = there.flat_map(|there| there.addresses);
                    *one = one.clone().with_addresses(addresses);
                }
                _ => {}
            }
        }
        if self.fault == Fault::LeavesOutStrangers {
            known.retain(|one| one.contact.is_some());
        }
    }
}

#[async_trait]
impl Contacts for People {
    async fn find_or_create(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut wanted: FindOrCreate,
    ) -> Answer<Result<FoundPerson, Problem>> {
        let call = &self.place(Method::FindOrCreate, call, &mut wanted.project);
        match self.fault {
            Fault::NeverWritesOver => wanted.fill = FillRule::EmptyOnly,
            Fault::AlwaysWritesOver => wanted.fill = FillRule::Overwrite,
            Fault::KeepsAddressesOfCode => forget_the_page(&mut wanted.source),
            Fault::LetsTheErasedBack => wanted.source.kind = SourceKind::SignedUp,
            Fault::KeepsWhatIsUndone => {
                let own = FakeTransaction::begin();
                let answer = self.inner.find_or_create(call, &own, wanted).await;
                own.keep();
                return answer;
            }
            _ => {}
        }
        let project = wanted.project;
        let found = self.inner.find_or_create(call, transaction, wanted).await?;
        let Ok(mut found) = found else {
            return Ok(found);
        };
        let there = self.in_first(call, project, found.contact.id).await;
        match (self.fault, there) {
            (Fault::SaysTheyAreKnown, _) => found.new_here = false,
            (Fault::GivesIdsWithATime, _) => found.contact.id = ContactId(CountedIds::nth(7)),
            (Fault::SharesTags, Some(there)) => found.contact.tags = there.tags,
            (Fault::SharesSources, Some(there)) => found.contact.sources.extend(there.sources),
            _ => {}
        }
        Ok(Ok(found))
    }

    async fn find(&self, call: &Call, mut wanted: FindContact) -> Answer<Option<Contact>> {
        let call = &self.place(Method::Find, call, &mut wanted.project);
        self.inner.find(call, wanted).await
    }

    async fn read(&self, call: &Call, mut wanted: ReadContacts) -> Answer<Vec<ReadContact>> {
        if self.fault == Fault::TakesAnyNumber {
            wanted.contacts.truncate(1);
        }
        let call = &self.place(Method::Read, call, &mut wanted.project);
        let mut read = Contacts::read(&self.inner, call, wanted).await?;
        match self.fault {
            Fault::AnswersWithTheOldId => {
                for one in &mut read {
                    one.contact.id = one.asked;
                }
            }
            Fault::LosesWhoWasMerged => read.retain(|one| one.asked == one.contact.id),
            _ => {}
        }
        Ok(read)
    }

    async fn update(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut update: UpdateContact,
    ) -> Answer<Result<Contact, Problem>> {
        let call = &self.place(Method::Update, call, &mut update.project);
        if self.fault == Fault::LetsModulesActAlone {
            update.actor = Actor::LocalOwner;
        }
        let (project, contact) = (update.project, update.contact);
        let updated = self.inner.update(call, transaction, update).await?;
        match (self.fault, updated) {
            (Fault::ForgetsWhoHasTheAddress, Err(problem)) if problem.code == "address_taken" => {
                Ok(Ok(self.one(call, project, contact).await.expect("them")))
            }
            (Fault::ForgetsTheIdOfTheAddress, Ok(mut contact)) => {
                contact.also.clear();
                Ok(Ok(contact))
            }
            (Fault::LetsEverySourceSpeak, Ok(mut contact)) => {
                for source in &mut contact.sources {
                    source.brought_address = true;
                }
                Ok(Ok(contact))
            }
            (_, updated) => Ok(updated),
        }
    }

    async fn tag(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut change: ChangeTags,
    ) -> Answer<Result<TagsChanged, Problem>> {
        let call = &self.place(Method::Tag, call, &mut change.project);
        if self.fault == Fault::GivesTagsToSome {
            for contact in &change.contacts {
                let one = ChangeTags {
                    contacts: vec![*contact],
                    ..change.clone()
                };
                let _ = self.inner.tag(call, transaction, one).await?;
            }
        }
        let count = u32::try_from(change.contacts.len()).expect("a small number");
        let everywhere = ChangeTags {
            project: FIRST,
            ..change.clone()
        };
        let changed = self.inner.tag(call, transaction, change).await?;
        let is_known = changed.as_ref().is_ok_and(|one| one.changed > 0);
        if is_known && self.fault == Fault::TagsEverywhere {
            let _ = self.inner.tag(call, transaction, everywhere).await?;
        }
        Ok(changed.map(|changed| {
            if self.fault == Fault::CountsEverybody {
                return TagsChanged { changed: count };
            }
            changed
        }))
    }

    async fn merge(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut merge: MergeContacts,
    ) -> Answer<Result<Contact, Problem>> {
        let call = &self.place(Method::Merge, call, &mut merge.project);
        self.inner.merge(call, transaction, merge).await
    }

    async fn to_send(&self, call: &Call, mut wanted: AskContacts) -> Answer<Vec<ToSend>> {
        let call = &self.place(Method::ToSend, call, &mut wanted.project);
        let mut found = self.inner.to_send(call, wanted).await?;
        if self.fault == Fault::HidesWhereItWasRead {
            for one in &mut found {
                one.hosts.clear();
            }
        }
        Ok(found)
    }

    async fn outreach_proof(
        &self,
        call: &Call,
        mut wanted: OneContact,
    ) -> Answer<Result<OutreachProof, Problem>> {
        let call = &self.place(Method::OutreachProof, call, &mut wanted.project);
        let contact = self.one(call, wanted.project, wanted.contact).await;
        let Some(mut contact) = contact else {
            return self.inner.outreach_proof(call, wanted).await;
        };
        if self.fault == Fault::ProvesByAnySource {
            let there = self.in_first(call, wanted.project, wanted.contact).await;
            let there = there.into_iter().flat_map(|there| there.sources);
            contact.sources.extend(there);
        }
        for known in &mut contact.sources {
            match self.fault {
                Fault::ProvesWhatIsForbidden => known.source.allows_mail = AllowsMail::Yes,
                Fault::ProvesWithoutAGround => known.source.basis = Basis::None,
                _ => {}
            }
        }
        Ok(OutreachProof::issue(wanted.project, &contact))
    }

    async fn known_by(&self, call: &Call, mut asked: AskKnownBy) -> Answer<Vec<KnownBy>> {
        if self.fault == Fault::TakesAnyNumber {
            asked.who.truncate(1);
        }
        let call = &self.place(Method::KnownBy, call, &mut asked.project);
        let mut known = self.inner.known_by(call, asked.clone()).await?;
        self.change_known(call, &asked, &mut known).await;
        Ok(known)
    }

    async fn known_by_here(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: AskKnownBy,
    ) -> Answer<Vec<KnownBy>> {
        if self.fault == Fault::TakesAnyNumber {
            asked.who.truncate(1);
        }
        if self.fault == Fault::ForgetsWhomItJustMade {
            return Ok(asked.who.iter().map(KnownBy::nobody).collect());
        }
        let call = &self.place(Method::KnownByHere, call, &mut asked.project);
        let people = &self.inner;
        let mut known = people
            .known_by_here(call, transaction, asked.clone())
            .await?;
        self.change_known(call, &asked, &mut known).await;
        Ok(known)
    }
}

#[async_trait]
impl Facts for People {
    async fn put(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut put: PutFacts,
    ) -> Answer<Result<Vec<FactId>, Problem>> {
        let call = &self.place(Method::PutFacts, call, &mut put.project);
        change_facts(self.fault, &mut put.facts);
        match self.fault {
            Fault::TakesFactsOfAnybody => {
                put.actor = Actor::Module(ModuleId::from_static("scoring"));
            }
            Fault::RefusesWhoHasMany => {
                if self.count(call, put.project, put.contact).await >= FACTS_OF_ONE {
                    return Ok(Err(too_many_facts()));
                }
            }
            Fault::DropsUnknownFields => {
                let names: Vec<_> = fields().into_iter().map(|one| one.name).collect();
                put.facts.retain(|fact| names.contains(&fact.name));
            }
            Fault::WritesSome => {
                for fact in &put.facts {
                    let one = PutFacts {
                        facts: vec![fact.clone()],
                        ..put.clone()
                    };
                    let _ = self.inner.put(call, transaction, one).await?;
                }
            }
            _ => {}
        }
        match self.inner.put(call, transaction, put).await? {
            Err(problem)
                if self.fault == Fault::TakesAnyNumberOfFacts && problem == too_many_facts() =>
            {
                Ok(Ok(Vec::new()))
            }
            written => Ok(written),
        }
    }

    async fn read(&self, call: &Call, mut wanted: ReadFacts) -> Answer<Vec<FactsOfOne>> {
        let call = &self.place(Method::ReadFacts, call, &mut wanted.project);
        let asked = wanted.contacts.clone();
        let project = wanted.project;
        let mut read = Facts::read(&self.inner, call, wanted).await?;
        match self.fault {
            Fault::ShowsStrangers => {
                let stranger = |asked: &ContactId| read.iter().all(|one| one.asked != *asked);
                let strangers: Vec<ContactId> = asked.into_iter().filter(stranger).collect();
                read.extend(strangers.into_iter().map(|asked| FactsOfOne {
                    asked,
                    facts: Vec::new(),
                }));
            }
            Fault::LosesFactsOfMerged => {
                for one in &mut read {
                    let person = self.one(call, project, one.asked).await;
                    if person.is_some_and(|person| person.id != one.asked) {
                        one.facts.clear();
                    }
                }
            }
            Fault::ErasesFactsEverywhere if self.erased.load(Ordering::SeqCst) => {
                for one in &mut read {
                    one.facts.clear();
                }
            }
            Fault::RemembersFacts => {
                let mut remembered = self.remembered.lock().expect("a free lock");
                for one in &mut read {
                    let known = remembered.iter().find(|known| known.asked == one.asked);
                    if let Some(known) = known.filter(|_| one.facts.is_empty()) {
                        *one = known.clone();
                    }
                }
                remembered.extend(read.iter().filter(|one| !one.facts.is_empty()).cloned());
            }
            _ => {}
        }
        Ok(read)
    }
}

#[async_trait]
impl ContactsAcross for People {
    async fn list(&self, call: &Call, mut wanted: ListAcross) -> Answer<Vec<PersonAcross>> {
        match self.fault {
            Fault::BeginsEachPageAnew => wanted.after = None,
            Fault::SearchesNothing => wanted.search.clear(),
            Fault::SearchesLetterByLetter if !is_as_stored(&wanted.search) => {
                return Ok(Vec::new());
            }
            Fault::TakesAnyPage => wanted.limit = wanted.limit.clamp(1, 100),
            _ => {}
        }
        let search = Address::parse(&wanted.search).ok();
        let call = &self.call(Method::List, call);
        let mut page = self.inner.list(call, wanted).await?;
        match (self.fault, search) {
            (Fault::NamesOneProject, _) => {
                for one in &mut page {
                    one.known_in.truncate(1);
                }
            }
            (Fault::SearchesTheAddressOfToday, Some(search)) => {
                let has_it = |known: &KnownIn| known.address.as_ref() == Some(&search);
                page.retain(|one| one.known_in.iter().any(has_it));
            }
            _ => {}
        }
        Ok(page)
    }

    async fn erase(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut wanted: EraseContact,
    ) -> Answer<Result<Erased, Problem>> {
        let call = &self.call(Method::Erase, call);
        self.erased.store(true, Ordering::SeqCst);
        match self.fault {
            Fault::MixesProjects(Method::Erase) => {
                wanted.project = wanted.project.map(|_| FIRST);
            }
            Fault::FollowsOneId if wanted.project.is_none() => {
                for project in [FIRST, SECOND] {
                    let one = EraseContact {
                        project: Some(project),
                        ..wanted.clone()
                    };
                    let _ = self.inner.erase(call, transaction, one).await?;
                }
                return Ok(Ok(Erased::default()));
            }
            Fault::ErasesEverywhere => wanted.project = None,
            Fault::LetsTheErasedStay => return Ok(wanted.check().map(|()| Erased::default())),
            Fault::SaysNobodyWasThere | Fault::SaysSomebodyWasThere => {
                let was_there = self.fault == Fault::SaysSomebodyWasThere;
                let erased = self.inner.erase(call, transaction, wanted).await?;
                return Ok(erased.map(|erased| Erased {
                    was_there,
                    ..erased
                }));
            }
            Fault::AsksNobodyWhoAskedFor => "somebody".clone_into(&mut wanted.asked_by),
            Fault::NamesCompaniesOfTheGone => {
                let named = StillNamed {
                    project: FIRST,
                    company: CompanyId(CountedIds::nth(7)),
                    carries: "Ines Example Ltd".to_owned(),
                };
                let erased = self.inner.erase(call, transaction, wanted).await?;
                return Ok(erased.map(|_| Erased {
                    still_named: vec![named],
                    was_there: true,
                    ..Erased::default()
                }));
            }
            Fault::KeepsWhatIsUndone => {
                let own = FakeTransaction::begin();
                let answer = self.inner.erase(call, &own, wanted).await;
                own.keep();
                return answer;
            }
            _ => {}
        }
        self.inner.erase(call, transaction, wanted).await
    }
}

#[async_trait]
impl Companies for People {
    async fn find_or_create(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut wanted: FindOrCreateCompany,
    ) -> Answer<Result<FoundCompany, Problem>> {
        let call = &self.place(Method::FindOrCreateCompany, call, &mut wanted.project);
        let name = wanted.name.clone();
        let is_of_many = |site: &String| site.contains("github.com");
        match self.fault {
            Fault::ForgetsTheSite if name.is_some() => wanted.site = None,
            Fault::TakesTheSiteOfMany if wanted.site.as_ref().is_some_and(is_of_many) => {
                wanted.site = Some("github-com.example.com".to_owned());
            }
            Fault::KeepsAddressesOfCode => forget_the_page(&mut wanted.source),
            Fault::SharesCompanies => wanted.project = ProjectId(CountedIds::nth(1)),
            Fault::KeepsWhatIsUndone => {
                let own = FakeTransaction::begin();
                let answer = self.companies.find_or_create(call, &own, wanted).await;
                own.keep();
                return answer;
            }
            _ => {}
        }
        let companies = &self.companies;
        let found = companies.find_or_create(call, transaction, wanted).await?;
        Ok(found.map(|mut found| {
            if self.fault == Fault::WritesOverTheName && name.is_some() {
                found.company.name = name;
            }
            found
        }))
    }

    async fn read(&self, call: &Call, mut wanted: ReadCompanies) -> Answer<Vec<ReadCompany>> {
        if self.fault == Fault::ShowsEveryFact {
            wanted.facts = fields().into_iter().map(|one| one.name).collect();
        }
        let call = &self.place(Method::ReadCompanies, call, &mut wanted.project);
        self.companies.read(call, wanted).await
    }

    async fn put(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut put: PutCompanyFacts,
    ) -> Answer<Result<Vec<FactId>, Problem>> {
        let call = &self.place(Method::PutCompanyFacts, call, &mut put.project);
        change_facts(self.fault, &mut put.facts);
        match self.fault {
            Fault::TakesFactsOfAnybody => {
                put.actor = Actor::Module(ModuleId::from_static("scoring"));
            }
            Fault::KeepsWhatIsUndone => {
                let own = FakeTransaction::begin();
                let answer = self.companies.put(call, &own, put).await;
                own.keep();
                return answer;
            }
            Fault::WritesSome => {
                for fact in &put.facts {
                    let one = PutCompanyFacts {
                        facts: vec![fact.clone()],
                        ..put.clone()
                    };
                    let _ = self.companies.put(call, transaction, one).await?;
                }
            }
            _ => {}
        }
        match self.companies.put(call, transaction, put).await? {
            Err(problem)
                if self.fault == Fault::TakesAnyNumberOfFacts
                    && problem == too_many_company_facts() =>
            {
                Ok(Ok(Vec::new()))
            }
            written => Ok(written),
        }
    }
}

/// What a careless implementation makes of facts before it looks at them.
fn change_facts(fault: Fault, facts: &mut [NewFact]) {
    for fact in facts {
        match fault {
            Fault::TakesWhatIsOlder => fact.observed_at = TEST_NOW,
            Fault::MixesWhatItIsAbout => fact.about = None,
            Fault::KeepsWhatEnded => fact.ends_at = None,
            Fault::KeepsAddressesOfCode => forget_the_page(&mut fact.source),
            Fault::TakesAnythingAbout if fact.name.as_str() == "scoring.city" => fact.about = None,
            _ => {}
        }
    }
}

/// Takes what was read on a page for something a person typed.
fn forget_the_page(source: &mut Source) {
    if source.kind == SourceKind::Page {
        source.kind = SourceKind::Typed;
        source.host = None;
        source.place.clear();
    }
}

/// Whether a search looks like a stored address already.
fn is_as_stored(search: &str) -> bool {
    search == search.trim().to_lowercase()
}

struct FakeBench {
    inner: Arc<People>,
    projects: AtomicU64,
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        let people = People {
            inner: FakePeople::default(),
            companies: FakeCompanies::default(),
            fault,
            remembered: Mutex::default(),
            erased: AtomicBool::new(false),
        };
        people.inner.declare(fields());
        people.companies.declare(fields());
        Self {
            inner: Arc::new(people),
            projects: AtomicU64::new(0),
        }
    }
}

#[async_trait]
impl Transactions for FakeBench {
    type Transaction = FakeTransaction;

    async fn begin(&self, _: WorkspaceId) -> FakeTransaction {
        FakeTransaction::begin()
    }

    async fn keep(&self, transaction: FakeTransaction) {
        transaction.keep();
    }

    async fn undo(&self, transaction: FakeTransaction) {
        transaction.undo();
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn people(&self) -> Arc<dyn Contacts> {
        self.inner.clone()
    }

    fn facts(&self) -> Arc<dyn Facts> {
        self.inner.clone()
    }

    fn across(&self) -> Arc<dyn ContactsAcross> {
        self.inner.clone()
    }

    fn companies(&self) -> Arc<dyn Companies> {
        self.inner.clone()
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let count = self.projects.fetch_add(1, Ordering::SeqCst);
        nth_project(count)
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+ $(,)?) => {{
            let mut failed = Vec::new();
            $(
                let bench = FakeBench::with(fault);
                let case = tokio::spawn(async move { conformance::$case(&bench).await });
                if case.await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(
        finding,
        filling,
        undoing,
        refusing,
        changing,
        tagging,
        merging,
        sending,
        knowing_every_name,
        answering_in_order,
        knowing_whom_it_just_made,
        proving,
        keeping_apart,
        noting,
        refusing_facts,
        keeping_facts,
        listing,
        erasing,
        erasing_every_id,
        finding_companies,
        knowing_companies,
        keeping_company_facts,
    )
}

#[test]
fn the_fields_of_the_suite_can_be_declared() {
    for field in fields() {
        assert_eq!(field.problems(), [] as [&str; 0], "{}", field.name);
    }
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::SaysTheyAreKnown, "finding"),
        (Fault::GivesIdsWithATime, "finding"),
        (Fault::NeverWritesOver, "filling"),
        (Fault::AlwaysWritesOver, "filling"),
        (Fault::KeepsWhatIsUndone, "undoing"),
        (Fault::KeepsAddressesOfCode, "refusing"),
        (Fault::LetsTheErasedBack, "refusing"),
        (Fault::ForgetsWhoHasTheAddress, "changing"),
        (Fault::ForgetsTheIdOfTheAddress, "changing"),
        (Fault::LetsEverySourceSpeak, "changing"),
        (Fault::LetsModulesActAlone, "changing"),
        (Fault::SharesTags, "keeping_apart"),
        (Fault::TagsEverywhere, "keeping_apart"),
        (Fault::SharesSources, "keeping_apart"),
        (Fault::ProvesByAnySource, "keeping_apart"),
        (Fault::CountsEverybody, "tagging"),
        (Fault::GivesTagsToSome, "tagging"),
        (Fault::AnswersWithTheOldId, "merging"),
        (Fault::LosesWhoWasMerged, "merging"),
        (Fault::HidesWhereItWasRead, "sending"),
        (Fault::TakesAnyNumber, "sending"),
        (Fault::KnowsTheAddressOfNow, "knowing_every_name"),
        (Fault::LosesWhoWasMerged, "knowing_every_name"),
        (Fault::SharesAddresses, "knowing_every_name"),
        (Fault::LeavesOutStrangers, "answering_in_order"),
        (Fault::TakesAnyNumber, "answering_in_order"),
        (Fault::LetsTheErasedStay, "answering_in_order"),
        (Fault::ForgetsWhomItJustMade, "knowing_whom_it_just_made"),
        (Fault::KeepsWhatIsUndone, "knowing_whom_it_just_made"),
        (Fault::ProvesWhatIsForbidden, "proving"),
        (Fault::ProvesWithoutAGround, "proving"),
        (Fault::TakesWhatIsOlder, "noting"),
        (Fault::MixesWhatItIsAbout, "noting"),
        (Fault::KeepsWhatEnded, "noting"),
        (Fault::WritesSome, "noting"),
        (Fault::DropsUnknownFields, "noting"),
        (Fault::ShowsStrangers, "noting"),
        (Fault::LosesFactsOfMerged, "keeping_facts"),
        (Fault::TakesAnyNumberOfFacts, "keeping_facts"),
        (Fault::RefusesWhoHasMany, "keeping_facts"),
        (Fault::TakesFactsOfAnybody, "refusing_facts"),
        (Fault::TakesAnythingAbout, "refusing_facts"),
        (Fault::KeepsAddressesOfCode, "refusing_facts"),
        (Fault::WritesSome, "refusing_facts"),
        (Fault::BeginsEachPageAnew, "listing"),
        (Fault::NamesOneProject, "listing"),
        (Fault::SearchesNothing, "listing"),
        (Fault::SearchesLetterByLetter, "listing"),
        (Fault::SearchesTheAddressOfToday, "listing"),
        (Fault::TakesAnyPage, "listing"),
        (Fault::ErasesEverywhere, "erasing"),
        (Fault::ErasesFactsEverywhere, "erasing"),
        (Fault::FollowsOneId, "erasing_every_id"),
        (Fault::LetsTheErasedStay, "erasing"),
        (Fault::SaysNobodyWasThere, "erasing"),
        (Fault::SaysSomebodyWasThere, "erasing"),
        (Fault::NamesCompaniesOfTheGone, "erasing"),
        (Fault::RemembersFacts, "erasing"),
        (Fault::AsksNobodyWhoAskedFor, "erasing"),
        (Fault::KeepsWhatIsUndone, "erasing"),
        (Fault::KeepsWhatIsUndone, "finding_companies"),
        (Fault::ForgetsTheSite, "finding_companies"),
        (Fault::TakesTheSiteOfMany, "finding_companies"),
        (Fault::KeepsAddressesOfCode, "finding_companies"),
        (Fault::WritesOverTheName, "finding_companies"),
        (Fault::SharesCompanies, "finding_companies"),
        (Fault::ShowsEveryFact, "knowing_companies"),
        (Fault::TakesWhatIsOlder, "knowing_companies"),
        (Fault::TakesFactsOfAnybody, "knowing_companies"),
        (Fault::TakesAnythingAbout, "knowing_companies"),
        (Fault::KeepsWhatIsUndone, "keeping_company_facts"),
        (Fault::WritesSome, "keeping_company_facts"),
        (Fault::KeepsWhatEnded, "keeping_company_facts"),
        (Fault::KeepsAddressesOfCode, "keeping_company_facts"),
        (Fault::TakesAnyNumberOfFacts, "keeping_company_facts"),
    ];
    let mixed = EVERY_METHOD.into_iter().flat_map(|method| {
        let elsewhere = [Fault::MixesWorkspaces(method), Fault::MixesProjects(method)];
        elsewhere.map(|fault| (fault, "keeping_apart"))
    });
    // The list of a workspace is asked for no project.
    let mixed = mixed.filter(|(fault, _)| *fault != Fault::MixesProjects(Method::List));
    for (fault, case) in table.into_iter().chain(mixed) {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}

#[tokio::test]
async fn the_made_up_people_are_there_as_a_project_would_write_them_down() {
    let people = FakePeople::default();
    let [acme, _] = two_workspaces();
    let project = ProjectId(CountedIds::nth(1));
    let ids = people.fill(acme.id, project);
    assert_eq!(ids.len(), made_up_people().len());
    let who = ids.iter().copied().map(WhoIs::Contact).collect();
    let wanted = AskContacts {
        project,
        contacts: ids,
    };
    let found = people.to_send(&call_in(&acme), wanted).await;
    let found = found.expect("an answer");
    let with_address = found.iter().filter(|one| one.address.is_some());
    assert_eq!(with_address.count(), 5, "one has a login only");
    let examples: Vec<bool> = found.iter().map(|one| one.example).collect();
    assert_eq!(examples, [false, false, false, false, false, true]);
    let call = call_in(&acme);
    let known = people.known_by(&call, AskKnownBy { project, who }).await;
    let known = known.expect("an answer").into_iter();
    let known: Vec<bool> = known.map(|one| one.example).collect();
    assert_eq!(known, examples);
}
