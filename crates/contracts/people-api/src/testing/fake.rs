// SPDX-License-Identifier: Apache-2.0
//! `people` in memory.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_mail_api::Address;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{FakeTransaction, TEST_NOW};
use time::{Duration, OffsetDateTime};
use uuid::Builder;

use super::made_up_people;
use super::noted::Noted;
use super::row::{
    bring_up_to_date, fill, note_source, part_sources_from_address, tags_after, take_in,
};
use crate::{
    AskContacts, AskKnownBy, ChangeTags, Contact, ContactId, Contacts, ContactsAcross, Elsewhere,
    EraseContact, Erased, FACTS_OF_ONE, FactId, Facts, FactsOfOne, FillRule, FindContact,
    FindOrCreate, FoundPerson, GivenChanges, GivenPerson, GivenTags, Known, KnownBy, KnownIn,
    ListAcross, LookFor, MAX_CUSTOM, MergeContacts, NewFact, OneContact, OutreachProof,
    PersonAcross, PersonField, Profile, PutFacts, ReadContact, ReadContacts, ReadFacts, SourceKind,
    TagsChanged, ToSend, UpdateContact, WhoIs, WrittenAddress, address_erased, address_taken,
    person_not_found, same_person, too_many_facts, too_many_fields, too_many_ids, too_many_tags,
};

/// What a workspace knows somebody by.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Mark {
    Address(Address),
    Login { host: String, login: String },
}

impl Mark {
    fn of(whom: &Known) -> Self {
        match whom {
            Known::Address(address) => Self::Address(address.clone()),
            Known::Elsewhere(Elsewhere { host, login, .. }) => Self::login(host, login),
        }
    }

    fn login(host: &str, login: &str) -> Self {
        Self::Login {
            host: host.trim().to_lowercase(),
            login: login.trim().to_lowercase(),
        }
    }

    fn wanted(whom: &LookFor) -> Option<Self> {
        match whom {
            LookFor::Address(address) => address.read().ok().map(Self::Address),
            LookFor::Login { host, login } => Some(Self::login(host, login)),
        }
    }
}

#[derive(Debug, Clone)]
struct Row {
    workspace: WorkspaceId,
    project: ProjectId,
    contact: Contact,
}

#[derive(Debug, Clone, Default)]
struct State {
    /// The id behind each address and each login, one for a whole workspace.
    ids: Vec<(WorkspaceId, Mark, ContactId)>,
    /// How many ids were made.
    made: u64,
    /// What each project knows.
    rows: Vec<Row>,
    erased: Vec<(WorkspaceId, Address)>,
    /// The fields the parts declare.
    declared: Vec<PersonField>,
    noted: Noted,
    /// How far the clock moved, a second for each change.
    seconds: i64,
}

/// The people without a database. A copy shares the same ones.
#[derive(Debug, Clone, Default)]
pub struct FakePeople(Arc<Mutex<State>>);

impl FakePeople {
    /// Writes the [made-up people](made_up_people) into a project, and answers their ids in the order of the file.
    pub fn fill(&self, workspace: WorkspaceId, project: ProjectId) -> Vec<ContactId> {
        let people = made_up_people().into_iter().map(|person| {
            let wanted = FindOrCreate {
                project,
                whom: person.whom,
                profile: person.profile,
                source: person.source,
                fill: FillRule::EmptyOnly,
                actor: ever_pinler_core::actor::Actor::LocalOwner,
            };
            let given = wanted.check().expect("a made-up person");
            let mut state = self.state();
            let found = state.find_or_create(workspace, &wanted, given);
            let id = found.expect("a new person").contact.id;
            let row = state.row(workspace, project, id).expect("their row");
            row.tags = person.tags;
            row.example = person.example;
            id
        });
        people.collect()
    }

    /// Declares fields, as a module does it. Without them nobody writes a fact.
    pub fn declare(&self, fields: impl IntoIterator<Item = PersonField>) {
        self.state().declared.extend(fields);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the people. A refusal changes nothing, and neither does a transaction that is undone.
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
        let shared = Arc::clone(&self.0);
        FakeTransaction::on_undo(transaction, move || {
            *shared.lock().unwrap_or_else(PoisonError::into_inner) = before;
        });
        changed
    }

    fn rows_of(&self, call: &Call, project: ProjectId) -> Answer<Vec<Contact>> {
        let workspace = call.scope()?.workspace();
        let state = self.state();
        let rows = state.rows.iter();
        let own = rows.filter(|row| row.workspace == workspace && row.project == project);
        Ok(own.map(|row| row.contact.clone()).collect())
    }
}

impl State {
    fn tick(&mut self) -> OffsetDateTime {
        self.seconds += 1;
        TEST_NOW + Duration::seconds(self.seconds)
    }

    fn known_id(&self, workspace: WorkspaceId, mark: &Mark) -> Option<ContactId> {
        let mut ids = self.ids.iter();
        let found = ids.find(|(owner, known, _)| *owner == workspace && known == mark);
        found.map(|(.., id)| *id)
    }

    /// The id behind an address or a login, made when the workspace has none.
    fn id_of(&mut self, workspace: WorkspaceId, mark: Mark) -> ContactId {
        if let Some(id) = self.known_id(workspace, &mark) {
            return id;
        }
        self.made += 1;
        let id = random_looking(self.made);
        self.ids.push((workspace, mark, id));
        id
    }

    fn row(
        &mut self,
        workspace: WorkspaceId,
        project: ProjectId,
        id: ContactId,
    ) -> Option<&mut Contact> {
        let mut rows = self.rows.iter_mut();
        let found = rows
            .find(|row| row.workspace == workspace && row.project == project && row.contact.is(id));
        found.map(|row| &mut row.contact)
    }

    /// Under which ids and addresses a project knows somebody.
    fn known_by(&mut self, workspace: WorkspaceId, project: ProjectId, who: &WhoIs) -> KnownBy {
        let id = match who {
            WhoIs::Contact(id) => Some(*id),
            WhoIs::Address(_) => who
                .address()
                .and_then(|address| self.known_id(workspace, &Mark::Address(address))),
        };
        let row = id.and_then(|id| self.row(workspace, project, id));
        let Some(row) = row.cloned() else {
            return KnownBy::nobody(who);
        };
        let ids = self.ids.iter().rev();
        let theirs = ids.filter(|(owner, _, id)| *owner == workspace && row.is(*id));
        let addresses = theirs.filter_map(|(_, mark, _)| match mark {
            Mark::Address(address) => Some(address.clone()),
            Mark::Login { .. } => None,
        });
        let known = KnownBy {
            contact: Some(row.id),
            also: row.also.clone(),
            address: row.address.clone(),
            addresses: Vec::new(),
            example: row.example,
        };
        known.with_addresses(addresses)
    }

    /// Whether the project may have these fields of its own beside the ones it has.
    fn fields_fit(&self, workspace: WorkspaceId, project: ProjectId, new: &Profile) -> bool {
        let rows = self.rows.iter();
        let own = rows.filter(|row| row.workspace == workspace && row.project == project);
        let known = own.flat_map(|row| row.contact.profile.custom.keys());
        let filled = new.custom.iter().filter(|(_, value)| !value.is_empty());
        let names: BTreeSet<&String> = known.chain(filled.map(|(name, _)| name)).collect();
        names.len() <= MAX_CUSTOM
    }

    fn find_or_create(
        &mut self,
        workspace: WorkspaceId,
        wanted: &FindOrCreate,
        given: GivenPerson,
    ) -> Result<FoundPerson, Problem> {
        if let Known::Address(address) = &given.whom {
            self.let_back(workspace, address, given.source.kind)?;
        }
        if !self.fields_fit(workspace, wanted.project, &given.profile) {
            return Err(too_many_fields());
        }
        let id = self.id_of(workspace, Mark::of(&given.whom));
        let now = self.tick();
        let new_here = self.row(workspace, wanted.project, id).is_none();
        if new_here {
            self.rows.push(Row {
                workspace,
                project: wanted.project,
                contact: nobody_yet(id, now),
            });
        }
        let row = self.row(workspace, wanted.project, id);
        let row = row.ok_or_else(Problem::internal)?;
        let before = row.clone();
        let found = bring_up_to_date(row, given, wanted.fill, new_here);
        if *row == before {
            return Ok(found);
        }
        row.changed_at = now;
        Ok(FoundPerson {
            contact: row.clone(),
            new_here,
        })
    }

    /// Somebody who was erased comes back only when they sign up.
    fn let_back(
        &mut self,
        workspace: WorkspaceId,
        address: &Address,
        kind: SourceKind,
    ) -> Result<(), Problem> {
        let is_theirs = |one: &(WorkspaceId, Address)| one.0 == workspace && one.1 == *address;
        if kind != SourceKind::SignedUp && self.erased.iter().any(is_theirs) {
            return Err(address_erased());
        }
        self.erased.retain(|one| !is_theirs(one));
        Ok(())
    }

    fn update(
        &mut self,
        workspace: WorkspaceId,
        update: &UpdateContact,
        given: GivenChanges,
    ) -> Result<Contact, Problem> {
        if !self.fields_fit(workspace, update.project, &given.changes) {
            return Err(too_many_fields());
        }
        let now = self.tick();
        let row = self.row(workspace, update.project, update.contact);
        let mut contact = row.ok_or_else(person_not_found)?.clone();
        let before = contact.clone();
        fill(&mut contact.profile, given.changes, FillRule::Overwrite);
        match (given.address, given.source) {
            (Some((address, source)), _) => {
                self.let_back(workspace, &address, source.kind)?;
                self.give_address(workspace, update.project, &mut contact, address)?;
                note_source(&mut contact, source, true);
            }
            (None, Some(source)) => note_source(&mut contact, source, false),
            (None, None) => {}
        }
        if contact != before {
            contact.changed_at = now;
        }
        let row = self.row(workspace, update.project, contact.id);
        *row.ok_or_else(person_not_found)? = contact.clone();
        Ok(contact)
    }

    /// The person keeps their id, and the id behind the new address becomes one of theirs.
    fn give_address(
        &mut self,
        workspace: WorkspaceId,
        project: ProjectId,
        contact: &mut Contact,
        address: Address,
    ) -> Result<(), Problem> {
        if contact.address.as_ref() == Some(&address) {
            return Ok(());
        }
        let id = self.id_of(workspace, Mark::Address(address.clone()));
        let holder = self.row(workspace, project, id);
        if let Some(holder) = holder.filter(|holder| holder.id != contact.id) {
            let name = holder.profile.name();
            return Err(address_taken(name.as_deref(), holder.id));
        }
        part_sources_from_address(contact);
        contact.address = Some(address);
        if !contact.is(id) {
            contact.also.push(id);
        }
        if contact.also.len() > crate::MAX_ALSO {
            return Err(too_many_ids());
        }
        Ok(())
    }

    fn tag(
        &mut self,
        workspace: WorkspaceId,
        change: &ChangeTags,
        given: &GivenTags,
    ) -> Result<TagsChanged, Problem> {
        let now = self.tick();
        let mut changed = 0;
        for id in &change.contacts {
            let Some(row) = self.row(workspace, change.project, *id) else {
                continue;
            };
            let tags = tags_after(&row.tags, &given.add, &given.take_off);
            let tags = tags.ok_or_else(too_many_tags)?;
            if row.tags != tags {
                row.tags = tags;
                row.changed_at = now;
                changed += 1;
            }
        }
        Ok(TagsChanged { changed })
    }

    fn merge(&mut self, workspace: WorkspaceId, merge: &MergeContacts) -> Result<Contact, Problem> {
        let now = self.tick();
        let mut find = |id| {
            let row = self.row(workspace, merge.project, id);
            row.cloned().ok_or_else(person_not_found)
        };
        let (mut stays, goes) = (find(merge.stays)?, find(merge.goes)?);
        if stays.id == goes.id {
            return Err(same_person());
        }
        let gone = goes.id;
        let place = |id: ContactId| (workspace, merge.project, id.0);
        self.noted.give(place(gone), place(stays.id));
        if !take_in(&mut stays, goes) {
            return Err(too_many_ids());
        }
        stays.changed_at = now;
        self.rows.retain(|row| {
            let is_here = row.workspace == workspace && row.project == merge.project;
            !(is_here && row.contact.id == gone)
        });
        let row = self.row(workspace, merge.project, stays.id);
        *row.ok_or_else(person_not_found)? = stays.clone();
        Ok(stays)
    }

    fn put(
        &mut self,
        workspace: WorkspaceId,
        put: &PutFacts,
        facts: Vec<NewFact>,
    ) -> Result<Vec<FactId>, Problem> {
        let row = self.row(workspace, put.project, put.contact);
        let place = (
            workspace,
            put.project,
            row.ok_or_else(person_not_found)?.id.0,
        );
        let before = self.noted.count(place);
        let facts = facts.into_iter().map(|fact| {
            self.made += 1;
            let new_id = FactId(random_looking(self.made).0);
            self.noted.put(place, fact, new_id)
        });
        let ids = facts.collect();
        let after = self.noted.count(place);
        // After a merge there can be more. Then a newer fact still replaces an older one.
        if after > FACTS_OF_ONE && after > before {
            return Err(too_many_facts());
        }
        Ok(ids)
    }

    /// Every id of somebody. One project can know an id that another one does not, and that one a third, so it goes on until
    /// no new one comes.
    fn ids_of(
        &self,
        contact: ContactId,
        is_there: impl Fn(WorkspaceId, ProjectId) -> bool,
    ) -> BTreeSet<ContactId> {
        let mut found = BTreeSet::from([contact]);
        loop {
            let before = found.len();
            for row in &self.rows {
                let contact = &row.contact;
                let is_theirs = found.iter().any(|id| contact.is(*id));
                if is_there(row.workspace, row.project) && is_theirs {
                    found.insert(contact.id);
                    found.extend(&contact.also);
                }
            }
            if found.len() == before {
                return found;
            }
        }
    }

    /// The people an address leads to, each by the id of their line. It can be one from before.
    fn with_address(&self, workspace: WorkspaceId, address: Address) -> BTreeSet<ContactId> {
        let Some(id) = self.known_id(workspace, &Mark::Address(address)) else {
            return BTreeSet::new();
        };
        let rows = self.rows.iter().filter(|row| row.workspace == workspace);
        let theirs = rows.filter(|row| row.contact.is(id));
        theirs.map(|row| row.contact.id).collect()
    }

    /// Whether anybody was there.
    fn erase(
        &mut self,
        workspace: WorkspaceId,
        contact: ContactId,
        project: Option<ProjectId>,
    ) -> bool {
        let is_there = |owner: WorkspaceId, at: ProjectId| {
            owner == workspace && project.is_none_or(|only| only == at)
        };
        let ids = self.ids_of(contact, is_there);
        self.noted
            .forget(|(owner, at, id)| is_there(*owner, *at) && ids.contains(&ContactId(*id)));
        let before = self.rows.len();
        self.rows.retain(|row| {
            let is_theirs = ids.iter().any(|id| row.contact.is(*id));
            !(is_there(row.workspace, row.project) && is_theirs)
        });
        let was_there = self.rows.len() < before;
        if project.is_some() {
            return was_there;
        }
        let is_theirs = |owner: WorkspaceId, id: &ContactId| owner == workspace && ids.contains(id);
        for (owner, mark, id) in &self.ids {
            if let Mark::Address(address) = mark
                && is_theirs(*owner, id)
            {
                self.erased.push((*owner, address.clone()));
            }
        }
        self.ids.retain(|(owner, _, id)| !is_theirs(*owner, id));
        was_there
    }

    /// One line for each person of a workspace, by their id.
    fn everybody(&self, workspace: WorkspaceId) -> Vec<PersonAcross> {
        let mut lines: BTreeMap<ContactId, Vec<KnownIn>> = BTreeMap::new();
        for row in self.rows.iter().filter(|row| row.workspace == workspace) {
            let known = KnownIn {
                project: row.project,
                name: row.contact.profile.name(),
                address: row.contact.address.clone(),
            };
            lines.entry(row.contact.id).or_default().push(known);
        }
        let lines = lines.into_iter();
        let lines = lines.map(|(contact, known_in)| PersonAcross { contact, known_in });
        lines.collect()
    }
}

fn nobody_yet(id: ContactId, now: OffsetDateTime) -> Contact {
    Contact {
        id,
        also: Vec::new(),
        address: None,
        elsewhere: Vec::new(),
        profile: Profile::default(),
        tags: Vec::new(),
        sources: Vec::new(),
        example: false,
        known_since: now,
        changed_at: now,
    }
}

/// An id in the form of a random one, the same in each run of a test.
fn random_looking(count: u64) -> ContactId {
    /// Odd, so no two numbers give the same id.
    const STRIDE: u128 = 0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835;
    let bits = u128::from(count).wrapping_mul(STRIDE);
    ContactId(Builder::from_random_bytes(bits.to_be_bytes()).into_uuid())
}

#[async_trait]
impl Contacts for FakePeople {
    async fn find_or_create(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        wanted: FindOrCreate,
    ) -> Answer<Result<FoundPerson, Problem>> {
        let workspace = call.scope()?.workspace();
        let given = match wanted.check() {
            Ok(given) => given,
            Err(problem) => return Ok(Err(problem)),
        };
        Ok(self.change(transaction, |state| {
            state.find_or_create(workspace, &wanted, given)
        }))
    }

    async fn find(&self, call: &Call, wanted: FindContact) -> Answer<Option<Contact>> {
        let workspace = call.scope()?.workspace();
        let mut state = self.state();
        let id = Mark::wanted(&wanted.whom).and_then(|mark| state.known_id(workspace, &mark));
        let row = id.and_then(|id| state.row(workspace, wanted.project, id));
        Ok(row.cloned())
    }

    async fn read(&self, call: &Call, wanted: ReadContacts) -> Answer<Vec<ReadContact>> {
        wanted.check()?;
        let rows = self.rows_of(call, wanted.project)?;
        let found = wanted.contacts.into_iter().filter_map(|asked| {
            let contact = rows.iter().find(|one| one.is(asked))?.clone();
            Some(ReadContact { asked, contact })
        });
        Ok(found.collect())
    }

    async fn update(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        update: UpdateContact,
    ) -> Answer<Result<Contact, Problem>> {
        let workspace = call.scope()?.workspace();
        update.actor.needs_somebody()?;
        let given = match update.check() {
            Ok(given) => given,
            Err(problem) => return Ok(Err(problem)),
        };
        Ok(self.change(transaction, |state| state.update(workspace, &update, given)))
    }

    async fn tag(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        change: ChangeTags,
    ) -> Answer<Result<TagsChanged, Problem>> {
        let workspace = call.scope()?.workspace();
        let given = match change.check()? {
            Ok(given) => given,
            Err(problem) => return Ok(Err(problem)),
        };
        Ok(self.change(transaction, |state| state.tag(workspace, &change, &given)))
    }

    async fn merge(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        merge: MergeContacts,
    ) -> Answer<Result<Contact, Problem>> {
        let workspace = call.scope()?.workspace();
        merge.actor.needs_somebody()?;
        Ok(self.change(transaction, |state| state.merge(workspace, &merge)))
    }

    async fn to_send(&self, call: &Call, wanted: AskContacts) -> Answer<Vec<ToSend>> {
        wanted.check()?;
        let rows = self.rows_of(call, wanted.project)?;
        let found = wanted.contacts.into_iter().filter_map(|asked| {
            let contact = rows.iter().find(|one| one.is(asked))?;
            Some(contact.to_send(asked))
        });
        Ok(found.collect())
    }

    async fn outreach_proof(
        &self,
        call: &Call,
        wanted: OneContact,
    ) -> Answer<Result<OutreachProof, Problem>> {
        let rows = self.rows_of(call, wanted.project)?;
        let contact = rows.iter().find(|one| one.is(wanted.contact));
        let contact = contact.ok_or_else(person_not_found);
        Ok(contact.and_then(|contact| OutreachProof::issue(wanted.project, contact)))
    }

    async fn known_by(&self, call: &Call, asked: AskKnownBy) -> Answer<Vec<KnownBy>> {
        asked.check()?;
        let workspace = call.scope()?.workspace();
        let mut state = self.state();
        let who = asked.who.iter();
        let known = who.map(|who| state.known_by(workspace, asked.project, who));
        Ok(known.collect())
    }

    async fn known_by_here(
        &self,
        call: &Call,
        _transaction: &dyn Transaction,
        asked: AskKnownBy,
    ) -> Answer<Vec<KnownBy>> {
        self.known_by(call, asked).await
    }
}

#[async_trait]
impl Facts for FakePeople {
    async fn put(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        put: PutFacts,
    ) -> Answer<Result<Vec<FactId>, Problem>> {
        let workspace = call.scope()?.workspace();
        let declared = self.state().declared.clone();
        let facts = match put.check(&declared)? {
            Ok(facts) => facts,
            Err(problem) => return Ok(Err(problem)),
        };
        Ok(self.change(transaction, |state| state.put(workspace, &put, facts)))
    }

    async fn read(&self, call: &Call, wanted: ReadFacts) -> Answer<Vec<FactsOfOne>> {
        wanted.check()?;
        let workspace = call.scope()?.workspace();
        let rows = self.rows_of(call, wanted.project)?;
        let state = self.state();
        let now = TEST_NOW + Duration::seconds(state.seconds);
        let found = wanted.contacts.into_iter().filter_map(|asked| {
            let contact = rows.iter().find(|one| one.is(asked))?.id;
            let facts = state.noted.of((workspace, wanted.project, contact.0), now);
            let facts = facts.into_iter();
            let facts = facts.filter(|one| wanted.names.contains(&one.fact.name));
            Some(FactsOfOne {
                asked,
                facts: facts.collect(),
            })
        });
        Ok(found.collect())
    }
}

#[async_trait]
impl ContactsAcross for FakePeople {
    async fn list(&self, call: &Call, wanted: ListAcross) -> Answer<Vec<PersonAcross>> {
        wanted.check()?;
        let workspace = call.scope()?.workspace();
        let state = self.state();
        let mut lines = state.everybody(workspace);
        let search = wanted.search.trim();
        if !search.is_empty() {
            let address = WrittenAddress::from(search).read().ok();
            let found = address.map(|address| state.with_address(workspace, address));
            let found = found.unwrap_or_default();
            lines.retain(|line| found.contains(&line.contact));
        }
        lines.retain(|line| wanted.after.is_none_or(|after| line.contact > after));
        lines.truncate(usize::try_from(wanted.limit).unwrap_or(usize::MAX));
        Ok(lines)
    }

    async fn erase(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        wanted: EraseContact,
    ) -> Answer<Result<Erased, Problem>> {
        let workspace = call.scope()?.workspace();
        if let Err(problem) = wanted.check() {
            return Ok(Err(problem));
        }
        Ok(self.change(transaction, |state| {
            Ok(Erased {
                was_there: state.erase(workspace, wanted.contact, wanted.project),
                ..Erased::default()
            })
        }))
    }
}
