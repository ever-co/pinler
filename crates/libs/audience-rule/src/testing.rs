// SPDX-License-Identifier: Apache-2.0
//! For tests: `people.audience@1` in memory. It answers with this library, so a rule means the same here and in the module
//! `people`. With it come the file of cases and the suite that this fake and the module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod file;
mod own_fields;
pub mod own_fields_conformance;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_approval_mark::mark;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_people_api::{
    AskOwnFields, Audience, CheckRule, CountGroup, ExplainRule, Explained, FieldKind, Group,
    GroupCount, GroupToRead, KeepSnapshot, MAX_IN_SNAPSHOT, MAX_OWN_IDS, NarrowSnapshot, OwnPeople,
    OwnQuestion, PageOfGroup, PersonField, Rule, RuleInWords, SNAPSHOT_STAYS, SegmentId, Snapshot,
    SnapshotId, TakeSnapshot, WhoFits, field_not_answered, segment_not_found, snapshot_not_found,
    too_many_people,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, TEST_NOW};
use time::OffsetDateTime;
use uuid::Uuid;

pub use file::{Case, File, Person};
pub use own_fields::{FakeOwnFields, own_field};

use crate::checked::{CheckedRule, check};
use crate::fields::Fields;
use crate::memory::{KnownValue, OnePerson};
use crate::own::{AnsweredRule, Held};
use crate::sentence::Named;

/// Somebody a project knows.
#[derive(Debug, Clone, Default)]
pub struct FakePerson {
    /// Whether their address is known.
    pub has_address: bool,
    /// Whether they are made up, to show a first project how people look.
    pub example: bool,
    /// What a rule can ask about them.
    pub known: Vec<KnownValue>,
}

type Place = (WorkspaceId, ProjectId);

/// Who fits, by their id.
type Fitting<'a> = Answer<Result<BTreeMap<ContactId, &'a FakePerson>, Problem>>;

/// How many people one page of a module names, few enough that the file needs several.
const OWN_PAGE: u32 = 20;

#[derive(Debug, Clone)]
struct Taken {
    place: Place,
    key: String,
    origin: Origin,
    people: BTreeSet<ContactId>,
    is_done: bool,
    snapshot: Snapshot,
}

/// What a snapshot was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Origin {
    Group(Group),
    Snapshot(SnapshotId),
}

#[derive(Debug, Clone, Default)]
struct State {
    people: BTreeMap<Place, BTreeMap<ContactId, FakePerson>>,
    segments: Vec<(Place, SegmentId, Rule)>,
    snapshots: Vec<Taken>,
    /// Who stayed in a project after a merge, and who went.
    merged: Vec<(Place, ContactId, ContactId)>,
    /// The names of tags and audiences in each project.
    names: BTreeMap<Place, BTreeMap<String, String>>,
    /// The parts a workspace switched off.
    off: BTreeSet<(WorkspaceId, ModuleId)>,
    made: u64,
}

/// The people of rules without a database. A copy shares the same ones.
#[derive(Debug, Clone)]
pub struct FakeAudience {
    fields: Arc<Fields>,
    /// The modules that answer for fields of their own.
    own: Vec<FakeOwnFields>,
    now: OffsetDateTime,
    state: Arc<Mutex<State>>,
}

impl FakeAudience {
    /// Nobody yet, with the fields a rule can ask. It is [`TEST_NOW`].
    #[must_use]
    pub fn new(fields: Fields) -> Self {
        Self {
            fields: Arc::new(fields),
            own: Vec::new(),
            now: TEST_NOW,
            state: Arc::default(),
        }
    }

    /// At another time, for the rules that ask about the last days.
    #[must_use]
    pub const fn at(mut self, now: OffsetDateTime) -> Self {
        self.now = now;
        self
    }

    /// With a module that answers for fields of its own. What [`put`](Self::put) says about them goes there.
    #[must_use]
    pub fn answered_by(mut self, own: FakeOwnFields) -> Self {
        let fields = Fields::clone(&self.fields).and_own(own.says(), true);
        self.fields = Arc::new(fields);
        self.own.push(own);
        self
    }

    /// Gives ids their names in a project, for the sentence of a rule. Another project does not know them.
    pub fn name(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        names: impl IntoIterator<Item = (String, String)>,
    ) {
        let mut state = self.state();
        let known = state.names.entry((workspace, project)).or_default();
        known.extend(names);
    }

    /// Switches a part off in a workspace, so no rule can ask its fields there.
    pub fn switch_off(&self, workspace: WorkspaceId, module: ModuleId) {
        self.state().off.insert((workspace, module));
    }

    /// Notes a person, or what is known about them from now on.
    pub fn put(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        contact: ContactId,
        mut person: FakePerson,
    ) {
        for own in &self.own {
            own.put(workspace, project, contact, person.known.clone());
        }
        let is_a_fact = |value: &KnownValue| self.fields.own(&value.field).is_none();
        person.known.retain(is_a_fact);
        let mut state = self.state();
        let people = state.people.entry((workspace, project)).or_default();
        people.insert(contact, person);
    }

    /// Makes two people of a project one. What is known about the one who goes fills what the other one lacks.
    pub fn merge(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        stays: ContactId,
        goes: ContactId,
    ) {
        let place = (workspace, project);
        let mut state = self.state();
        let people = state.people.entry(place).or_default();
        let gone = people.remove(&goes).expect("the one who goes");
        let stayed = people.get_mut(&stays).expect("the one who stays");
        stayed.has_address |= gone.has_address;
        let more = gone.known.into_iter().filter(|value| {
            let field = self.fields.named(&value.field);
            let has_several = field.is_some_and(|field| field.kind == FieldKind::Id);
            let same =
                |known: &KnownValue| (&known.field, known.about) == (&value.field, value.about);
            !stayed.known.contains(value) && (has_several || !stayed.known.iter().any(same))
        });
        let more: Vec<KnownValue> = more.collect();
        stayed.known.extend(more);
        for (at, stays_now, _) in &mut state.merged {
            if *at == place && *stays_now == goes {
                *stays_now = stays;
            }
        }
        state.merged.push((place, stays, goes));
    }

    /// Erases a person from one project, or from the whole workspace. They are in no snapshot there, with none of their
    /// ids.
    pub fn erase(&self, workspace: WorkspaceId, contact: ContactId, project: Option<ProjectId>) {
        let is_there = |(of, at): &Place| *of == workspace && project.is_none_or(|one| one == *at);
        let mut state = self.state();
        let state = &mut *state;
        for (place, people) in &mut state.people {
            if is_there(place) {
                people.remove(&contact);
            }
        }
        for taken in &mut state.snapshots {
            if !is_there(&taken.place) {
                continue;
            }
            let merged = state.merged.iter();
            let merged = merged.filter(|(at, stays, _)| *at == taken.place && *stays == contact);
            for id in merged.map(|(_, _, goes)| *goes).chain([contact]) {
                taken.people.remove(&id);
            }
            taken.snapshot.count = count_of(&taken.people);
        }
    }

    /// Saves a rule under a name.
    pub fn add_segment(&self, workspace: WorkspaceId, project: ProjectId, rule: Rule) -> SegmentId {
        let mut state = self.state();
        let id = SegmentId(state.next_id());
        state.segments.push(((workspace, project), id, rule));
        id
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The fields a rule can ask in a workspace.
    fn fields_in(&self, state: &State, workspace: WorkspaceId) -> Fields {
        let off = state.off.iter().filter(|(of, _)| *of == workspace);
        let all = Fields::clone(&self.fields);
        off.fold(all, |fields, (_, module)| fields.without(module))
    }

    /// Everybody who fits, or only those of these people who do.
    fn fitting<'a>(
        &self,
        state: &'a State,
        place: Place,
        group: &Group,
        named: Option<&[ContactId]>,
    ) -> Fitting<'a> {
        let rule = match state.rule_of(place, group) {
            Ok(rule) => rule,
            Err(refused) => return Ok(Err(refused)),
        };
        let fields = self.fields_in(state, place.0);
        let checked = match check(rule, &fields) {
            Ok(checked) => checked,
            Err(refused) => return Ok(Err(refused)),
        };
        if let (None, Err(refused)) = (named, checked.check_countable()) {
            return Ok(Err(refused));
        }
        let ids = named.map(|named| state.every_id(place, named));
        let answered = self.answered(place, checked, ids.as_deref())?;
        let people = state.people.get(&place).into_iter().flatten();
        let people = people.filter(|(id, _)| named.is_none_or(|named| named.contains(id)));
        let fitting = people.filter(|(id, person)| {
            let ids = state.every_id(place, &[**id]);
            answered.ask(&person.at(&ids, self.now))
        });
        Ok(Ok(fitting.map(|(id, person)| (*id, person)).collect()))
    }

    /// Everybody of a group without anybody made up.
    fn who_counts<'a>(&self, state: &'a State, place: Place, group: &Group) -> Fitting<'a> {
        let people = self.fitting(state, place, group, None)?;
        Ok(people.map(without_examples))
    }

    /// The rule with what the modules say about their own fields: of people with these ids, or of everybody.
    fn answered<'a>(
        &self,
        place: Place,
        rule: CheckedRule<'a>,
        ids: Option<&[ContactId]>,
    ) -> Answer<AnsweredRule<'a>> {
        let mut held = Held::default();
        for request in rule.own_questions() {
            let mut modules = self.own.iter();
            let own = modules.find(|own| own.says().name == request.by);
            let own = own.expect("the module that declared the field");
            let mut ask =
                |whom: OwnPeople| self.ask_module(place, own, &request.asked, whom, &mut held);
            match ids {
                None => ask(from_the_start())?,
                Some(ids) => {
                    let mut parts = ids.chunks(MAX_OWN_IDS);
                    parts.try_for_each(|part| ask(OwnPeople::These(part.to_vec())))?;
                }
            }
        }
        rule.answered(&held)
    }

    /// Asks a module, page after page. When it does not answer in time, whoever asked the rule is asked again.
    fn ask_module(
        &self,
        (workspace, project): Place,
        own: &FakeOwnFields,
        questions: &[OwnQuestion],
        whom: OwnPeople,
        held: &mut Held,
    ) -> Answer<()> {
        let mut ask = AskOwnFields {
            project,
            now: self.now,
            asked: questions.to_vec(),
            whom,
        };
        loop {
            let answers = own.answer(workspace, &ask).map_err(|_| {
                let first = self.fields.named(&questions[0].field);
                field_not_answered(&first.expect("a declared field").label)
            })?;
            let next = answers.next;
            held.take(questions, answers)?;
            match (&mut ask.whom, next) {
                (OwnPeople::Everybody { after, .. }, Some(_)) => *after = next,
                _ => return Ok(()),
            }
        }
    }

    /// Puts one snapshot back to `before` when the transaction is undone, or takes it away when there was none. Whoever was
    /// erased since then does not come back: they are no longer in the snapshot it is made from either.
    fn undo_with(&self, transaction: &dyn Transaction, id: SnapshotId, before: Option<Taken>) {
        let shared = self.clone();
        FakeTransaction::on_undo(transaction, move || {
            let mut state = shared.state();
            let snapshots = &mut state.snapshots;
            let at = snapshots.iter().position(|one| one.snapshot.id == id);
            match (at, before) {
                (Some(at), Some(mut before)) => {
                    let mut others = snapshots.iter();
                    let source =
                        others.find(|one| before.origin == Origin::Snapshot(one.snapshot.id));
                    let source = source.expect("the snapshot it is made from");
                    before
                        .people
                        .retain(|contact| source.people.contains(contact));
                    before.snapshot.count = count_of(&before.people);
                    snapshots[at] = before;
                }
                (Some(at), None) => drop(snapshots.remove(at)),
                (None, _) => {}
            }
        });
    }
}

const fn from_the_start() -> OwnPeople {
    OwnPeople::Everybody {
        after: None,
        limit: OWN_PAGE,
    }
}

fn without_examples(
    mut people: BTreeMap<ContactId, &FakePerson>,
) -> BTreeMap<ContactId, &FakePerson> {
    people.retain(|_, person| !person.example);
    people
}

impl FakePerson {
    const fn at<'a>(&'a self, ids: &'a [ContactId], now: OffsetDateTime) -> OnePerson<'a> {
        OnePerson {
            ids,
            known: self.known.as_slice(),
            now,
        }
    }
}

fn count_of<T>(people: impl IntoIterator<Item = T>) -> u32 {
    u32::try_from(people.into_iter().count()).unwrap_or(u32::MAX)
}

fn place_of(call: &Call, project: ProjectId) -> Answer<Place> {
    Ok((call.scope()?.workspace(), project))
}

fn key_in_use(key: &str) -> CallError {
    let log = format!("the key {key} belongs to another snapshot");
    CallError::permanent("key_in_use", log)
}

impl State {
    fn next_id(&mut self) -> Uuid {
        self.made += 1;
        CountedIds::nth(0x5E6_0000 + self.made)
    }

    fn rule_of<'a>(&'a self, place: Place, group: &'a Group) -> Result<&'a Rule, Problem> {
        match group {
            Group::Rule(rule) => Ok(rule),
            Group::Segment(wanted) => {
                let mut segments = self.segments.iter();
                let found = segments.find(|(at, id, _)| *at == place && id == wanted);
                found.map(|(_, _, rule)| rule).ok_or_else(segment_not_found)
            }
        }
    }

    /// Every id these people have or had in a project: a merge gives somebody a second one.
    fn every_id(&self, place: Place, people: &[ContactId]) -> Vec<ContactId> {
        let merged = self.merged.iter();
        let had = merged.filter(|(at, stays, _)| *at == place && people.contains(stays));
        let had = had.map(|(_, _, goes)| *goes);
        people.iter().copied().chain(had).collect()
    }

    fn name(&self, place: Place, named: Named<'_>) -> Option<String> {
        let key = match named {
            Named::Value(value) => value.to_owned(),
            Named::About(id) => id.to_string(),
        };
        self.names.get(&place)?.get(&key).cloned()
    }

    fn with_key(&self, place: Place, key: &str) -> Option<usize> {
        let mut snapshots = self.snapshots.iter();
        snapshots.position(|taken| taken.place == place && taken.key == key)
    }

    fn keep(&mut self, id: SnapshotId, until: OffsetDateTime) -> Option<Snapshot> {
        let mut snapshots = self.snapshots.iter_mut();
        let taken = snapshots.find(|taken| taken.snapshot.id == id)?;
        taken.snapshot.kept_until = until;
        Some(taken.snapshot.clone())
    }

    /// A snapshot that is complete.
    fn done(&self, place: Place, id: SnapshotId) -> Result<&Taken, Problem> {
        let mut snapshots = self.snapshots.iter();
        let found =
            snapshots.find(|one| one.place == place && one.snapshot.id == id && one.is_done);
        found.ok_or_else(snapshot_not_found)
    }
}

#[async_trait]
impl Audience for FakeAudience {
    async fn check(&self, call: &Call, asked: CheckRule) -> Answer<Result<RuleInWords, Problem>> {
        let place = place_of(call, asked.project)?;
        let state = self.state();
        let fields = self.fields_in(&state, place.0);
        Ok(check(&asked.rule, &fields).map(|checked| RuleInWords {
            sentence: checked.sentence(|_: &PersonField, named| state.name(place, named)),
            fields: checked.asks(),
        }))
    }

    async fn count(&self, call: &Call, asked: CountGroup) -> Answer<Result<GroupCount, Problem>> {
        let place = place_of(call, asked.project)?;
        let state = self.state();
        let counted = self.who_counts(&state, place, &asked.group)?;
        Ok(counted.map(|people| GroupCount {
            people: count_of(&people),
            with_address: count_of(people.values().filter(|person| person.has_address)),
        }))
    }

    async fn page(
        &self,
        call: &Call,
        asked: PageOfGroup,
    ) -> Answer<Result<Vec<ContactId>, Problem>> {
        if let Err(refused) = asked.check()? {
            return Ok(Err(refused));
        }
        let place = place_of(call, asked.project)?;
        let state = self.state();
        let fitting = |group: Group| {
            let people = self.fitting(&state, place, &group, None)?;
            Ok(people.map(|people| people.into_keys().collect()))
        };
        let people: Result<BTreeSet<ContactId>, Problem> = match asked.group {
            GroupToRead::Snapshot(id) => state.done(place, id).map(|one| one.people.clone()),
            GroupToRead::Rule(rule) => fitting(Group::Rule(rule))?,
            GroupToRead::Segment(id) => fitting(Group::Segment(id))?,
        };
        let limit = usize::try_from(asked.limit).unwrap_or(usize::MAX);
        let is_next = |id: &ContactId| asked.after.is_none_or(|after| *id > after);
        Ok(people.map(|people| people.into_iter().filter(is_next).take(limit).collect()))
    }

    async fn who_fits(
        &self,
        call: &Call,
        asked: WhoFits,
    ) -> Answer<Result<Vec<ContactId>, Problem>> {
        if let Err(refused) = asked.check()? {
            return Ok(Err(refused));
        }
        let place = place_of(call, asked.project)?;
        let state = self.state();
        let fitting = self.fitting(&state, place, &asked.group, Some(&asked.contacts))?;
        Ok(fitting.map(without_examples).map(|people| {
            let named = asked.contacts.into_iter();
            named.filter(|id| people.contains_key(id)).collect()
        }))
    }

    async fn explain(&self, call: &Call, asked: ExplainRule) -> Answer<Result<Explained, Problem>> {
        let place = place_of(call, asked.project)?;
        let state = self.state();
        let fields = self.fields_in(&state, place.0);
        let checked = match check(&asked.rule, &fields) {
            Ok(checked) => checked,
            Err(refused) => return Ok(Err(refused)),
        };
        let people = state.people.get(&place);
        let Some(person) = people.and_then(|people| people.get(&asked.contact)) else {
            return Ok(Ok(Explained {
                fits: false,
                conditions: Vec::new(),
            }));
        };
        let words = |_: &PersonField, named: Named<'_>| state.name(place, named);
        let ids = state.every_id(place, &[asked.contact]);
        let answered = self.answered(place, checked, Some(&ids))?;
        Ok(Ok(answered.explain(&person.at(&ids, self.now), words)))
    }

    async fn snapshot(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: TakeSnapshot,
    ) -> Answer<Result<Snapshot, Problem>> {
        if let Err(refused) = asked.check()? {
            return Ok(Err(refused));
        }
        let place = place_of(call, asked.project)?;
        let mut state = self.state();
        let origin = Origin::Group(asked.group.clone());
        if let Some(index) = state.with_key(place, &asked.key) {
            let taken = &state.snapshots[index];
            if taken.origin != origin {
                return Err(key_in_use(&asked.key));
            }
            return Ok(Ok(taken.snapshot.clone()));
        }
        let rule = match state.rule_of(place, &asked.group) {
            Ok(rule) => rule.clone(),
            Err(refused) => return Ok(Err(refused)),
        };
        let people: BTreeSet<ContactId> = match self.who_counts(&state, place, &asked.group)? {
            Ok(people) => people.into_keys().collect(),
            Err(refused) => return Ok(Err(refused)),
        };
        let count = count_of(&people);
        if count > MAX_IN_SNAPSHOT {
            return Ok(Err(too_many_people(count)));
        }
        let mark =
            mark(&rule).map_err(|error| CallError::permanent("no_mark", error.to_string()))?;
        let snapshot = Snapshot {
            id: SnapshotId(state.next_id()),
            count,
            mark,
            at: self.now,
            kept_until: self.now + SNAPSHOT_STAYS,
        };
        self.undo_with(transaction, snapshot.id, None);
        state.snapshots.push(Taken {
            place,
            key: asked.key,
            origin,
            people,
            is_done: true,
            snapshot: snapshot.clone(),
        });
        Ok(Ok(snapshot))
    }

    async fn narrow(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: NarrowSnapshot,
    ) -> Answer<Result<Snapshot, Problem>> {
        asked.check()?;
        let place = place_of(call, asked.project)?;
        let mut state = self.state();
        let source = match state.done(place, asked.snapshot) {
            Ok(source) => source.clone(),
            Err(refused) => return Ok(Err(refused)),
        };
        let origin = Origin::Snapshot(asked.snapshot);
        let known = state.with_key(place, &asked.key);
        let before = known.map(|index| state.snapshots[index].clone());
        let index = if let Some(index) = known {
            index
        } else {
            let id = SnapshotId(state.next_id());
            state.snapshots.push(Taken {
                key: asked.key.clone(),
                origin: origin.clone(),
                is_done: false,
                snapshot: Snapshot {
                    id,
                    kept_until: self.now + SNAPSHOT_STAYS,
                    ..source.snapshot.clone()
                },
                ..source
            });
            state.snapshots.len() - 1
        };
        let taken = &mut state.snapshots[index];
        if taken.origin != origin {
            return Err(key_in_use(&asked.key));
        }
        let goes = |contact: &ContactId| asked.without.contains(contact);
        if taken.is_done && taken.people.iter().any(goes) {
            let log = format!("the snapshot {} is complete", asked.key);
            return Err(CallError::permanent("snapshot_done", log));
        }
        taken.people.retain(|contact| !goes(contact));
        taken.snapshot.count = count_of(&taken.people);
        taken.is_done |= asked.is_last;
        let snapshot = taken.snapshot.clone();
        self.undo_with(transaction, snapshot.id, before);
        Ok(Ok(snapshot))
    }

    async fn keep(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: KeepSnapshot,
    ) -> Answer<Result<Snapshot, Problem>> {
        let place = place_of(call, asked.project)?;
        let mut state = self.state();
        let before = match state.done(place, asked.snapshot) {
            Ok(taken) => taken.snapshot.kept_until,
            Err(refused) => return Ok(Err(refused)),
        };
        let until = asked.kept_until(self.now, before);
        let (kept, shared) = (state.keep(asked.snapshot, until), self.clone());
        FakeTransaction::on_undo(transaction, move || {
            shared.state().keep(asked.snapshot, before);
        });
        Ok(kept.ok_or_else(snapshot_not_found))
    }
}
