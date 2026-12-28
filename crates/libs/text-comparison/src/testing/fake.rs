// SPDX-License-Identifier: Apache-2.0
//! The comparisons in memory. The states and the sentences come from this library, as in the module.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_templates_api as api;
use ever_pinler_templates_api::{
    Compared, ComparisonId, ComparisonStands, ComparisonState, Letter, Measure, PickTexts,
    ReadComparisons, StartComparison, StopComparison, TellCounts, TemplateComparisons, TextCount,
    VersionId, comparison_not_found, template_not_found,
};
use ever_pinler_test_utils::{CountedIds, FakeTransaction, TEST_NOW};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::{Comparison, Counted, Sent, State, Text, verdict};

/// A project of a workspace.
type Place = (WorkspaceId, ProjectId);

/// So long after each text had its number a mail still counts.
const STILL_COUNTS: Duration = Duration::days(2);

/// So long after the last mail that counts people are waited for.
const WAIT: Duration = Duration::days(2);

/// A mail that went out, and when somebody did what with it.
#[derive(Debug, Clone)]
struct Mail {
    place: Place,
    message: Uuid,
    /// Nothing until somebody says that it went out. A click can be heard of first.
    sent: Option<(VersionId, OffsetDateTime)>,
    did: Vec<(Measure, OffsetDateTime)>,
}

#[derive(Debug, Clone)]
struct Kept {
    place: Place,
    key: String,
    stands: ComparisonStands,
    is_stopped: bool,
    /// What another module said last, and when it counted.
    told: Option<TellCounts>,
}

#[derive(Debug, Clone)]
struct Held {
    now: OffsetDateTime,
    comparisons: Vec<Kept>,
    mails: Vec<Mail>,
    /// The versions a project has.
    versions: BTreeMap<VersionId, Place>,
}

/// The comparisons without a database. A copy shares the same ones.
#[derive(Debug, Clone)]
pub struct FakeComparisons(Arc<Mutex<Held>>);

impl Default for FakeComparisons {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Held {
            now: TEST_NOW,
            comparisons: Vec::new(),
            mails: Vec::new(),
            versions: BTreeMap::new(),
        })))
    }
}

impl FakeComparisons {
    /// Sets the clock.
    pub fn turn_to(&self, now: OffsetDateTime) {
        self.held().now = now;
    }

    /// Adds a version of a text of a project.
    pub fn add_version(&self, workspace: WorkspaceId, project: ProjectId) -> VersionId {
        let mut held = self.held();
        let id = VersionId(CountedIds::nth(0x7E_0000 + held.versions.len() as u64));
        held.versions.insert(id, (workspace, project));
        id
    }

    /// A mail with this version went out, as `delivery` says it.
    pub fn sent(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        message: Uuid,
        version: VersionId,
        at: OffsetDateTime,
    ) {
        let mut held = self.held();
        let mail = held.mail((workspace, project), message);
        mail.sent.get_or_insert((version, at));
    }

    /// Somebody clicked in this mail or answered it.
    pub fn did(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        message: Uuid,
        measure: Measure,
        at: OffsetDateTime,
    ) {
        let mut held = self.held();
        let mail = held.mail((workspace, project), message);
        mail.did.push((measure, at));
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the comparisons. A refusal changes nothing, and neither does a transaction that is undone.
    fn change<T>(
        &self,
        transaction: &dyn Transaction,
        change: impl FnOnce(&mut Held) -> Answer<Result<T, Problem>>,
    ) -> Answer<Result<T, Problem>> {
        let mut held = self.held();
        let before = held.comparisons.clone();
        let changed = change(&mut held);
        if !matches!(changed, Ok(Ok(_))) {
            held.comparisons = before;
            return changed;
        }
        let shared = self.clone();
        FakeTransaction::on_undo(transaction, move || shared.held().comparisons = before);
        changed
    }
}

impl Held {
    fn mail(&mut self, place: Place, message: Uuid) -> &mut Mail {
        let is_it = |mail: &Mail| (mail.place, mail.message) == (place, message);
        let known = self.mails.iter().position(is_it);
        let at = known.unwrap_or_else(|| {
            self.mails.push(Mail {
                place,
                message,
                sent: None,
                did: Vec::new(),
            });
            self.mails.len() - 1
        });
        &mut self.mails[at]
    }

    fn find(&mut self, place: Place, id: ComparisonId) -> Option<&mut Kept> {
        let mut comparisons = self.comparisons.iter_mut();
        comparisons.find(|one| (one.place, one.stands.id) == (place, id))
    }

    fn start(&mut self, place: Place, asked: StartComparison) -> Result<ComparisonStands, Problem> {
        asked.check()?;
        let is_it = |one: &&Kept| one.place == place && one.key == asked.key;
        if let Some(id) = self.comparisons.iter().find(is_it).map(|one| one.stands.id) {
            return self.look_at(place, id).ok_or_else(comparison_not_found);
        }
        if let Compared::Mails(texts) = &asked.compared {
            let is_here = |version| self.versions.get(version) == Some(&place);
            if !texts.iter().flatten().all(is_here) {
                return Err(template_not_found());
            }
        }
        let texts = asked.compared.count();
        let mut stands = ComparisonStands {
            id: ComparisonId(CountedIds::nth(0xC0_0000 + self.comparisons.len() as u64)),
            record: asked.record,
            compared: asked.compared,
            measure: asked.measure,
            planned: asked.planned,
            state: ComparisonState::Waits,
            counts: vec![TextCount { got: 0, did: 0 }; texts],
            words: String::new(),
            started_at: self.now,
        };
        look(&mut stands, false, None, self.now);
        self.comparisons.push(Kept {
            place,
            key: asked.key,
            stands: stands.clone(),
            is_stopped: false,
            told: None,
        });
        Ok(stands)
    }

    /// Brings one up to date. A result it has stays.
    fn look_at(&mut self, place: Place, id: ComparisonId) -> Option<ComparisonStands> {
        let (now, mails) = (self.now, self.mails.clone());
        let one = self.find(place, id)?;
        if one.stands.state.goes_on().is_some() {
            return Some(one.stands.clone());
        }
        let span = match (&one.stands.compared, &one.told) {
            (Compared::Mails(texts), _) => {
                let sent: Vec<Mail> = mails
                    .into_iter()
                    .filter(|mail| mail.place == place)
                    .collect();
                let (counts, span) = count(&one.stands, texts, &sent);
                one.stands.counts = counts;
                span
            }
            (Compared::Others(_), Some(told)) => {
                one.stands.counts.clone_from(&told.counts);
                let was_shown = told.counts.iter().any(|count| count.got > 0);
                was_shown.then_some(Sent {
                    first: told.first_at,
                    last: told.counted_at,
                })
            }
            (Compared::Others(_), None) => None,
        };
        look(&mut one.stands, one.is_stopped, span, now);
        Some(one.stands.clone())
    }
}

/// How many got each text and how many of them did what decides, with the first and the last mail that count.
fn count(
    stands: &ComparisonStands,
    texts: &[Vec<VersionId>],
    mails: &[Mail],
) -> (Vec<TextCount>, Option<Sent>) {
    let of_text = |versions: &Vec<VersionId>| {
        let sent = mails.iter().filter_map(|mail| {
            let (version, at) = mail.sent?;
            let counts = versions.contains(&version) && at >= stands.started_at;
            counts.then_some((at, mail))
        });
        let mut sent: Vec<_> = sent.collect();
        sent.sort_by_key(|(at, _)| *at);
        sent
    };
    let mut sent: Vec<Vec<_>> = texts.iter().map(of_text).collect();
    let planned = usize::try_from(stands.planned).expect("a number of people");
    let full = sent.iter().map(|sent| sent.get(planned - 1));
    let full: Option<Vec<_>> = full.map(|last| last.map(|(at, _)| *at)).collect();
    if let Some(full) = full.and_then(|all| all.into_iter().max()) {
        for sent in &mut sent {
            sent.retain(|(at, _)| *at <= full + STILL_COUNTS);
        }
    }
    let all = || sent.iter().flatten().map(|(at, _)| *at);
    let span = all().min().zip(all().max());
    let until = span.map(|(_, last)| last + WAIT);
    let counts = sent.iter().map(|sent| {
        let did = sent.iter().filter(|(_, mail)| {
            let mut did = mail.did.iter();
            did.any(|(measure, at)| *measure == stands.measure && Some(*at) <= until)
        });
        TextCount {
            got: u32::try_from(sent.len()).expect("a small number"),
            did: u32::try_from(did.count()).expect("a small number"),
        }
    });
    let counts = counts.collect();
    (counts, span.map(|(first, last)| Sent { first, last }))
}

/// Says what can be said now.
fn look(stands: &mut ComparisonStands, is_stopped: bool, sent: Option<Sent>, now: OffsetDateTime) {
    let texts = stands.counts.iter().map(|count| Text {
        people: count.got,
        did: count.did,
    });
    let comparison = Comparison {
        counted: match stands.measure {
            Measure::Clicked => Counted::Clicked,
            Measure::Answered => Counted::Answered,
            Measure::FilledIn => Counted::FilledIn,
        },
        planned: stands.planned,
        texts: texts.collect(),
        sent,
        is_stopped,
    };
    let verdict = verdict(&comparison, now).expect("a comparison that was checked");
    stands.words = verdict.words();
    stands.state = match verdict.state() {
        State::Waits => ComparisonState::Waits,
        State::TooEarly { looks_on } => ComparisonState::TooEarly {
            looks_on: *looks_on,
        },
        State::Better { text, .. } => ComparisonState::Better(letter(*text)),
        State::NoDifference { .. } => ComparisonState::NoDifference,
        State::Stopped => ComparisonState::Stopped,
    };
}

const fn letter(letter: crate::Letter) -> Letter {
    match letter {
        crate::Letter::A => Letter::A,
        crate::Letter::B => Letter::B,
        crate::Letter::C => Letter::C,
        crate::Letter::D => Letter::D,
    }
}

/// The letter of one, always the same for the same comparison.
fn pick(comparison: ComparisonId, getter: api::Getter, texts: usize) -> Letter {
    let mut hasher = DefaultHasher::new();
    (comparison.0, getter).hash(&mut hasher);
    let texts = u64::try_from(texts).expect("two to four");
    let place = usize::try_from(hasher.finish() % texts).expect("two to four");
    Letter::ALL[place]
}

#[async_trait]
impl TemplateComparisons for FakeComparisons {
    async fn start(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: StartComparison,
    ) -> Answer<Result<ComparisonStands, Problem>> {
        let place = (call.scope()?.workspace(), asked.project);
        self.change(transaction, |held| Ok(held.start(place, asked)))
    }

    async fn stop(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: StopComparison,
    ) -> Answer<Result<ComparisonStands, Problem>> {
        let place = (call.scope()?.workspace(), asked.project);
        self.change(transaction, |held| {
            // What can be said already is said first: a result it has stays.
            held.look_at(place, asked.comparison);
            let Some(one) = held.find(place, asked.comparison) else {
                return Ok(Err(comparison_not_found()));
            };
            one.is_stopped = true;
            let stands = held.look_at(place, asked.comparison);
            Ok(stands.ok_or_else(comparison_not_found))
        })
    }

    async fn pick(&self, call: &Call, asked: PickTexts) -> Answer<Result<Vec<Letter>, Problem>> {
        asked.check()?;
        let place = (call.scope()?.workspace(), asked.project);
        let mut held = self.held();
        let Some(one) = held.find(place, asked.comparison) else {
            return Ok(Err(comparison_not_found()));
        };
        let (id, texts) = (one.stands.id, one.stands.compared.count());
        let getters = asked.getters.into_iter();
        Ok(Ok(getters.map(|getter| pick(id, getter, texts)).collect()))
    }

    async fn read(&self, call: &Call, asked: ReadComparisons) -> Answer<Vec<ComparisonStands>> {
        asked.check()?;
        let place = (call.scope()?.workspace(), asked.project);
        let mut held = self.held();
        let ids = asked.comparisons.into_iter();
        Ok(ids.filter_map(|id| held.look_at(place, id)).collect())
    }

    async fn tell(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        told: TellCounts,
    ) -> Answer<Result<(), Problem>> {
        let place = (call.scope()?.workspace(), told.project);
        self.change(transaction, |held| {
            let Some(one) = held.find(place, told.comparison) else {
                return Ok(Err(comparison_not_found()));
            };
            told.check(&one.stands.compared)?;
            let known = one.told.as_ref();
            if known.is_none_or(|known| known.counted_at < told.counted_at) {
                let comparison = told.comparison;
                one.told = Some(told);
                held.look_at(place, comparison);
            }
            Ok::<_, CallError>(Ok(()))
        })
    }
}
