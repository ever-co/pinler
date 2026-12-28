// SPDX-License-Identifier: Apache-2.0
//! A module brings something that starts an automation and what an automation does. The engine finds both without knowing the
//! module, and a step that is asked twice with one key is done once. A [`Fault`] in the module shows that each rule is seen.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_approvals_api::{
    Approval, Approver, Covers, Fingerprint, People, PersonMark, PurposeKind, approval_outdated,
};
use ever_pinler_automation_api::{
    ActionAsked, ActionDecl, ActionDescribed, ActionTold, BringsPerson, Cost, DropPrepared, Effect,
    PrepareStep, Prepared, RunStep, Runs, Sends, Settings, SettingsForm, Start, StepResult,
    StepSender, TriggerAsked, TriggerDecl, TriggerDescribed, TriggerTold, fits,
};
use ever_pinler_catalog_api::{Field, FieldKind, Named};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Resend;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{DeclName, EventType, ModuleId, RecordKind};
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::record::{Cause, RecordRef};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_events::{Audience, Event, EventDecl, EventEnvelope};
use ever_pinler_http::ApiResult;
use ever_pinler_inbox_api::{GroupId, SenderId};
use ever_pinler_module_api::{Answers, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_host::Registry;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use ever_pinler_test_utils::TEST_NOW;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::support::{Heard, VERSION, module, start, start_heard};

const POST: ModuleId = ModuleId::from_static("post");
const ARRIVED: DeclName = DeclName::from_static("post.arrived");
const FOLLOWED: DeclName = DeclName::from_static("post.followed");
const SEND: DeclName = DeclName::from_static("post.send");
const FORWARD: DeclName = DeclName::from_static("post.forward");
const HERE: ProjectId = ProjectId(Uuid::from_u128(1));
const INES: ContactId = ContactId(Uuid::from_u128(2));

fn mark(byte: u8) -> Fingerprint {
    Fingerprint::from([byte; 32])
}

const NEWS: AudienceId = AudienceId(Uuid::from_u128(3));
const OTHERS: AudienceId = AudienceId(Uuid::from_u128(4));

/// What the letter "welcome" is.
fn welcome() -> Sends {
    Sends {
        purpose: PurposeKind::Marketing,
        texts: vec![mark(1)],
        sender: StepSender {
            id: SenderId(Uuid::from_u128(5)),
            mark: mark(2),
        },
        audience: Some(NEWS),
    }
}

fn letter(number: u128) -> RecordRef {
    RecordRef::new(
        POST,
        RecordKind::from_static("letter"),
        Uuid::from_u128(number),
    )
}

fn text(title: &str) -> Field {
    Field::new(FieldKind::String, title)
}

fn settings(json: serde_json::Value) -> Settings {
    serde_json::from_value(json).expect("an object")
}

fn arrived() -> TriggerDecl {
    TriggerDecl {
        name: ARRIVED,
        words: "A letter arrives".to_owned(),
        event: EventType::from_static("post.letter.arrived.v1"),
        form: SettingsForm::none().with("street", text("Street")),
        brings: BringsPerson::Always,
        gives: Named::from_iter([("street".to_owned(), text("Street"))]),
        follows: false,
    }
}

/// Somebody follows a link of a letter that this module sent.
fn followed() -> TriggerDecl {
    TriggerDecl {
        name: FOLLOWED,
        words: "Somebody follows a link".to_owned(),
        event: EventType::from_static("post.link.followed.v1"),
        form: SettingsForm::none(),
        gives: Named::default(),
        ..arrived()
    }
}

fn send() -> ActionDecl {
    ActionDecl {
        name: SEND,
        words: "Send a letter".to_owned(),
        form: SettingsForm::none().needs("letter", text("Letter")),
        effect: Effect::Sends,
        costs_money: true,
        runs: Runs::Inside,
        needs_person: true,
        prepares: true,
        gives: Named::default(),
        sets_off: Vec::new(),
        ended_by: Vec::new(),
        resend: Resend::Safe,
    }
}

/// Runs outside, in a job of its own.
fn forward() -> ActionDecl {
    ActionDecl {
        name: FORWARD,
        words: "Forward a letter".to_owned(),
        effect: Effect::Changes,
        costs_money: false,
        runs: Runs::Outside,
        prepares: false,
        ..send()
    }
}

/// A letter went on to somebody else.
#[derive(Serialize, Deserialize, JsonSchema)]
struct LetterForwarded {
    letter: Uuid,
}

impl Event for LetterForwarded {
    const TYPE: EventType = EventType::from_static("post.letter.forwarded.v1");
    const DESCRIPTION: &'static str = "A letter went on to somebody else.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.letter)
    }
}

/// What this module does wrong.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Fault {
    #[default]
    None,
    /// What comes back from outside does not say which automation it was.
    ForgetsTheCause,
    /// It sends, and says neither what nor what is missing.
    KeepsQuiet,
    /// Behind the same settings stands another audience than the one a person read.
    ExchangesTheAudience,
    /// It sends once more after an answer that was lost.
    SendsAgain,
    /// It keeps the first words when somebody wants others.
    KeepsTheFirstWords,
    /// It keeps the words of somebody who left.
    KeepsWhatIsDropped,
    /// Its letters name no group.
    ForgetsTheGroup,
    /// What somebody follows is the stay the letter was for, and not the letter.
    NamesTheStay,
}

/// Knows whom a letter is about.
struct Arrivals;

#[async_trait]
impl Answers<TriggerDecl> for Arrivals {
    async fn answer(
        &self,
        _: &ModuleContext,
        _: &TenantScope,
        asked: &TriggerAsked,
    ) -> ApiResult<TriggerTold> {
        Ok(match asked {
            TriggerAsked::Happened(event) => TriggerTold::Happened(Some(Start {
                project: HERE,
                contact: Some(INES),
                record: None,
                at: event.occurred_at,
                values: settings(json!({ "street": event.data["street"] })),
            })),
            TriggerAsked::Describe { settings, .. } => TriggerTold::Described(TriggerDescribed {
                sentence: format!("A letter arrives from {}", settings["street"]),
                problems: Vec::new(),
                last_30_days: Some(4),
            }),
            TriggerAsked::Follow { .. } => TriggerTold::Followed,
        })
    }
}

/// A letter that was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SentLetter {
    record: RecordRef,
    audience: Option<AudienceId>,
    /// Whose it is, and which letters go with it.
    of: (RecordRef, Option<GroupId>),
}

/// Knows in which letter a link stood.
struct Links(Fault);

#[async_trait]
impl Answers<TriggerDecl> for Links {
    async fn answer(
        &self,
        _: &ModuleContext,
        _: &TenantScope,
        asked: &TriggerAsked,
    ) -> ApiResult<TriggerTold> {
        let TriggerAsked::Happened(event) = asked else {
            return Ok(TriggerTold::Followed);
        };
        let place = match self.0 {
            Fault::NamesTheStay => "stay",
            _ => "letter",
        };
        let record = event.data[place].as_str().and_then(RecordRef::read);
        Ok(TriggerTold::Happened(Some(Start {
            project: HERE,
            contact: Some(INES),
            record,
            at: event.occurred_at,
            values: Settings::new(),
        })))
    }
}

/// What was sent, by the key of the step.
type Sent = Arc<Mutex<BTreeMap<String, SentLetter>>>;

/// The letters that wait for a yes, by the key of the step and the number of the wording.
type Drafts = Arc<Mutex<BTreeMap<(String, u32), Prepared>>>;

/// The setting that makes the service lose its answer.
const LOST: &str = "lose the answer";

/// Sends the letter "welcome" and knows no other.
struct Letterbox {
    sent: Sent,
    drafts: Drafts,
    fault: Fault,
}

impl Letterbox {
    /// Writes the letter of a step, once for each wording. A model writes it, so each one costs something.
    fn prepare(&self, asked: &PrepareStep) -> Prepared {
        let wording = match self.fault {
            Fault::KeepsTheFirstWords => 1,
            _ => asked.wording,
        };
        let mut drafts = self.drafts.lock().unwrap_or_else(PoisonError::into_inner);
        if self.fault != Fault::KeepsTheFirstWords && asked.step.prepared.is_some() {
            drafts.retain(|(key, one), _| *key != asked.step.key || *one >= wording);
        }
        let draft = || Prepared {
            record: letter(100 + u128::from(wording)),
            mark: Fingerprint::from([100 + u8::try_from(wording).unwrap_or(u8::MAX); 32]),
            cost: Cost::MicroUsd(700),
        };
        let place = (asked.step.key.clone(), wording);
        drafts.entry(place).or_insert_with(draft).clone()
    }

    fn drop_drafts(&self, asked: &DropPrepared) {
        if self.fault != Fault::KeepsWhatIsDropped {
            let mut drafts = self.drafts.lock().unwrap_or_else(PoisonError::into_inner);
            drafts.retain(|(key, _), _| *key != asked.key);
        }
    }

    /// What a step with these settings sends, as this module knows it now.
    fn sends(&self, settings: &Settings) -> Option<Sends> {
        let is_known = settings.get("letter") == Some(&json!("welcome"));
        let mut sends = is_known.then(welcome)?;
        if self.fault == Fault::ExchangesTheAudience {
            sends.audience = Some(OTHERS);
        }
        Some(sends)
    }
}

/// Hands letters to a service outside.
struct Forwarder(Fault);

#[async_trait]
impl Answers<ActionDecl> for Forwarder {
    async fn answer(
        &self,
        cx: &ModuleContext,
        scope: &TenantScope,
        asked: &ActionAsked,
    ) -> ApiResult<ActionTold> {
        let ActionAsked::Run(step) = asked else {
            return Ok(ActionTold::Described(ActionDescribed {
                sentence: "Forward the letter".to_owned(),
                problems: Vec::new(),
                asks_each: false,
                sends: None,
                sets_off: Vec::new(),
                highest_cost: Cost::Free,
                leaves: Vec::new(),
            }));
        };
        forward().check_step(step)?;
        let cause = (self.0 != Fault::ForgetsTheCause).then(|| step.cause.clone());
        let txn = cx.txn(scope).await?.caused_by(cause);
        let forwarded = LetterForwarded {
            letter: step.what_for.id,
        };
        cx.events().emit(&txn, &forwarded).await?;
        txn.commit().await?;
        Ok(ActionTold::Ran(StepResult::Done {
            record: None,
            values: Settings::new(),
            cost: Cost::Free,
            at: TEST_NOW,
        }))
    }
}

#[async_trait]
impl Answers<ActionDecl> for Letterbox {
    async fn answer(
        &self,
        _: &ModuleContext,
        _: &TenantScope,
        asked: &ActionAsked,
    ) -> ApiResult<ActionTold> {
        let settings = match asked {
            ActionAsked::Describe { settings, .. } => settings,
            ActionAsked::Prepare(asked) => {
                send().check_prepare(asked)?;
                return Ok(ActionTold::Prepared(self.prepare(asked)));
            }
            ActionAsked::Drop(_) | ActionAsked::Run(_) => {
                return Err(Problem::invalid("Ask this in a transaction.", Vec::new()).into());
            }
        };
        let sends = self.sends(settings);
        let unknown = sends.is_none().then(|| FieldProblem {
            path: "letter".to_owned(),
            message: "is not there any more".to_owned(),
        });
        let is_quiet = self.fault == Fault::KeepsQuiet;
        Ok(ActionTold::Described(ActionDescribed {
            sentence: "Send the letter".to_owned(),
            problems: Vec::from_iter(unknown.filter(|_| !is_quiet)),
            asks_each: false,
            sends: sends.filter(|_| !is_quiet),
            sets_off: Vec::new(),
            highest_cost: Cost::Free,
            leaves: Vec::new(),
        }))
    }

    async fn answer_within(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        asked: &ActionAsked,
    ) -> ApiResult<ActionTold> {
        let step = match asked {
            ActionAsked::Describe { .. } | ActionAsked::Prepare(_) => {
                return self.answer(cx, txn.scope(), asked).await;
            }
            ActionAsked::Drop(asked) => {
                self.drop_drafts(asked);
                return Ok(ActionTold::Dropped);
            }
            ActionAsked::Run(step) => step,
        };
        send().check_step(step)?;
        // The audience a person read stands in the step. What the module knows by now can be another one.
        let sends = match self.fault {
            Fault::ExchangesTheAudience => self.sends(&step.settings),
            _ => step.sends.clone(),
        };
        let audience = sends.and_then(|sends| sends.audience);
        let mut sent = self.sent.lock().unwrap_or_else(PoisonError::into_inner);
        let group = step.group.filter(|_| self.fault != Fault::ForgetsTheGroup);
        let next = SentLetter {
            record: letter(sent.len() as u128 + 1),
            audience,
            of: (step.what_for.clone(), group),
        };
        let is_lost = step.given.contains_key(LOST);
        if is_lost && self.fault == Fault::SendsAgain && sent.contains_key(&step.key) {
            sent.insert(format!("{} again", step.key), next.clone());
        }
        let record = sent.entry(step.key.clone()).or_insert(next).record.clone();
        if is_lost {
            let (record, at) = (Some(record), TEST_NOW);
            return Ok(ActionTold::Ran(StepResult::NotKnown { record, at }));
        }
        Ok(ActionTold::Ran(StepResult::Done {
            record: Some(record),
            values: Settings::new(),
            cost: Cost::Free,
            at: TEST_NOW,
        }))
    }
}

/// Knows letters. It names no automation.
#[derive(Default)]
struct Post {
    sent: Sent,
    drafts: Drafts,
    fault: Fault,
}

impl Module for Post {
    fn id(&self) -> ModuleId {
        POST
    }

    fn manifest(&self) -> Manifest {
        let manifest = Manifest::module(POST, "Post", "Brings letters.", VERSION);
        manifest.declares::<TriggerDecl>().declares::<ActionDecl>()
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![EventDecl::of::<LetterForwarded>()]
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.declares(arrived(), Arrivals);
        registrar.declares(followed(), Links(self.fault));
        let letterbox = Letterbox {
            sent: Arc::clone(&self.sent),
            drafts: Arc::clone(&self.drafts),
            fault: self.fault,
        };
        registrar.declares(send(), letterbox);
        registrar.declares(forward(), Forwarder(self.fault));
    }
}

fn step(key: &str) -> RunStep {
    let sends = welcome();
    let whoever_enters = People::WhoEnters {
        rule: mark(4),
        most_a_day: None,
    };
    let covers = Covers {
        people: Some(whoever_enters),
        sender: Some(sends.sender.mark.clone()),
        plan: Some(mark(5)),
        ..Covers::texts(sends.texts.clone())
    };
    RunStep {
        key: key.to_owned(),
        project: HERE,
        contact: Some(INES),
        what_for: letter(7),
        owner: None,
        group: None,
        settings: settings(json!({ "letter": "welcome" })),
        given: Settings::new(),
        approval: Some(Approval::issue(
            covers,
            mark(3),
            Approver::LocalOwner,
            TEST_NOW,
        )),
        sends: Some(sends),
        highest_cost: Cost::Free,
        leaves: Vec::new(),
        prepared: None,
        actor: Actor::LocalOwner,
        cause: Cause::by(letter(8), None),
    }
}

#[tokio::test]
async fn an_event_finds_what_it_starts() {
    let registry = Registry::default().module(Post::default());
    let registry = registry.module(module("search"));
    assert_eq!(registry.problems(&VERSION), Vec::<String>::new());
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let search = running.context("search");
    let starts = search.declared::<TriggerDecl>(&scope);
    let event = json!({
        "id": Uuid::from_u128(5),
        "type": "post.letter.arrived.v1",
        "occurred_at": "2026-03-02T09:00:00Z",
        "workspace": scope.workspace(),
        "data": { "street": "Harbour Road" },
    });
    let event: EventEnvelope = serde_json::from_value(event).expect("an event");

    let hears = |start: &TriggerDecl| {
        let is_it = start.event == event.event_type;
        is_it.then(|| TriggerAsked::Happened(Box::new(event.clone())))
    };
    let mut told = starts.ask_each(hears).await.expect("the answers");
    let told = told.pop().expect("one start listens");
    let answer = told.answer.expect("an answer");
    let began = answer.happened(&told.what.name).expect("its answer");
    let began = began.expect("something happened");
    told.what.check(&began).expect("what it declares");
    assert_eq!((began.project, began.contact), (HERE, Some(INES)));
    let of_street = |street: &str| settings(json!({ "street": street }));
    assert!(fits(&of_street("Harbour Road"), &began.values));
    assert!(!fits(&of_street("Mill Lane"), &began.values));

    let describe = TriggerAsked::Describe {
        project: HERE,
        settings: of_street("Mill Lane"),
    };
    let described = starts.ask_one(&ARRIVED, &describe).await;
    let described = described.expect("an answer").described(&ARRIVED);
    assert_eq!(described.expect("its answer").last_30_days, Some(4));
}

#[tokio::test]
async fn a_step_that_is_asked_twice_is_done_once() {
    let database = TestDatabase::migrated([]).await;
    let db = database.app().await;
    let post = Post::default();
    let sent = Arc::clone(&post.sent);
    let registry = Registry::default().module(post).module(module("search"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    let search = running.context("search");
    let steps = search.declared::<ActionDecl>(&scope);
    let count = || sent.lock().expect("a free lock").len();

    let unread = RunStep {
        approval: None,
        ..step("stay:1:s1:1")
    };
    let unread = ActionAsked::Run(Box::new(unread));
    let refused = steps.ask_one_within(&txn, &SEND, &unread).await;
    let log = refused.expect_err("nobody said yes").log;
    let expected = "not_ready: post.send: nobody said yes to it";
    assert_eq!(log.as_deref(), Some(expected));
    assert_eq!(count(), 0, "nothing was sent");

    let run = ActionAsked::Run(Box::new(step("stay:1:s1:1")));
    let first = steps.ask_one_within(&txn, &SEND, &run).await;
    let first = first.expect("an answer").ran(&SEND).expect("its answer");
    send().check_result(&first).expect("what it declares");
    let again = steps.ask_one_within(&txn, &SEND, &run).await;
    assert_eq!(again.expect("an answer").ran(&SEND), Ok(first));
    assert_eq!(count(), 1, "one letter");
    let next = ActionAsked::Run(Box::new(step("stay:1:s2:1")));
    let next = steps.ask_one_within(&txn, &SEND, &next).await;
    next.expect("an answer");
    assert_eq!(count(), 2, "another step is another letter");
    let sent = sent.lock().expect("a free lock");
    let to: Vec<_> = sent.values().map(|letter| letter.audience).collect();
    assert_eq!(to, [Some(NEWS); 2], "the audience a person read");
}

/// The causes that stand on what the module sends after a step outside.
async fn causes_after(fault: Fault, step: RunStep) -> Vec<Option<Cause>> {
    let database = TestDatabase::migrated([]).await;
    let heard = Arc::new(Heard::default());
    let post = Post {
        fault,
        ..Post::default()
    };
    let registry = Registry::default().module(post).module(module("search"));
    let running = start_heard(&registry, database.app().await, &heard).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let search = running.context("search");
    let run = ActionAsked::Run(Box::new(step));
    let steps = search.declared::<ActionDecl>(&scope);
    let told = steps.ask_one(&FORWARD, &run).await.expect("an answer");
    let result = told.ran(&FORWARD).expect("its answer");
    forward().check_result(&result).expect("what it declares");
    heard.take().into_iter().map(|event| event.cause).collect()
}

#[tokio::test]
async fn what_a_step_outside_brings_back_names_its_automation() {
    let first = Cause::by(letter(8), None);
    let second = Cause::by(letter(9), Some(&first));
    let step = RunStep {
        cause: second.clone(),
        ..step("stay:1:s1:1")
    };
    let told = causes_after(Fault::None, step.clone()).await;
    assert_eq!(told, [Some(second)]);
    let told = causes_after(Fault::ForgetsTheCause, step).await;
    assert_eq!(told, [None], "the fault is seen");
}

/// What a step says it does with this letter.
async fn described(fault: Fault, letter: &str) -> ActionDescribed {
    let post = Post {
        fault,
        ..Post::default()
    };
    let registry = Registry::default().module(post).module(module("search"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let search = running.context("search");
    let describe = ActionAsked::Describe {
        project: HERE,
        settings: settings(json!({ "letter": letter })),
    };
    let steps = search.declared::<ActionDecl>(&scope);
    let told = steps.ask_one(&SEND, &describe).await.expect("an answer");
    told.described(&SEND).expect("its answer")
}

#[tokio::test]
async fn a_step_that_sends_says_what_or_what_is_missing() {
    let whole = described(Fault::None, "welcome").await;
    assert_eq!(whole.sends, Some(welcome()));
    let gone = described(Fault::None, "goodbye").await;
    assert_eq!((gone.sends.clone(), gone.problems.len()), (None, 1));
    for described in [whole, gone] {
        assert_eq!(send().check(&described), Ok(()));
    }
    for letter in ["welcome", "goodbye"] {
        let quiet = described(Fault::KeepsQuiet, letter).await;
        let refused = send().check(&quiet).expect_err("the fault is seen");
        assert_eq!(refused.code, "wrong_description");
    }
}

#[tokio::test]
async fn nobody_exchanges_the_audience_after_the_yes() {
    let step = step("stay:1:s1:1");
    let now = described(Fault::None, "welcome").await;
    assert_eq!(now.is_still(&step), Ok(()));
    let now = described(Fault::ExchangesTheAudience, "welcome").await;
    assert_eq!(send().check(&now), Ok(()), "it holds together");
    assert_eq!(now.is_still(&step), Err(approval_outdated()));
}

/// What comes of a step inside whose answer was lost, asked twice, with the number of letters after it.
async fn lost(fault: Fault) -> (Vec<StepResult>, usize) {
    let database = TestDatabase::migrated([]).await;
    let db = database.app().await;
    let post = Post {
        fault,
        ..Post::default()
    };
    let sent = Arc::clone(&post.sent);
    let registry = Registry::default().module(post).module(module("search"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    let search = running.context("search");
    let steps = search.declared::<ActionDecl>(&scope);
    let run = RunStep {
        given: settings(json!({ LOST: true })),
        ..step("stay:1:s1:1")
    };
    let run = ActionAsked::Run(Box::new(run));
    let mut results = Vec::new();
    for _ in 0..2 {
        let told = steps.ask_one_within(&txn, &SEND, &run).await;
        let result = told.expect("an answer").ran(&SEND).expect("its answer");
        send().check_result(&result).expect("what it declares");
        results.push(result);
    }
    let count = sent.lock().expect("a free lock").len();
    (results, count)
}

#[tokio::test]
async fn a_step_inside_can_say_that_nobody_knows() {
    let (results, letters) = lost(Fault::None).await;
    let not_known = StepResult::NotKnown {
        record: Some(letter(1)),
        at: TEST_NOW,
    };
    assert_eq!(not_known.counts_from(), Some(TEST_NOW));
    assert_eq!(results, [not_known.clone(), not_known]);
    assert_eq!(letters, 1, "nothing goes again by itself");
    let (_, letters) = lost(Fault::SendsAgain).await;
    assert_eq!(letters, 2, "the fault is seen");
}

/// The letter as it is first, the same question once more, and the letter after somebody wrote other words. Then the person
/// leaves, and the number says how many drafts are left.
async fn made_ready(fault: Fault) -> ([Prepared; 3], usize) {
    let database = TestDatabase::migrated([]).await;
    let db = database.app().await;
    let post = Post {
        fault,
        ..Post::default()
    };
    let drafts = Arc::clone(&post.drafts);
    let registry = Registry::default().module(post).module(module("search"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    let search = running.context("search");
    let steps = search.declared::<ActionDecl>(&scope);
    let ask = async |wording, before: Option<Prepared>| {
        let asked = PrepareStep {
            step: RunStep {
                approval: None,
                prepared: before,
                ..step("stay:1:s1:1")
            },
            wording,
            words: (wording > 1).then(|| letter(50)),
        };
        let asked = ActionAsked::Prepare(Box::new(asked));
        let told = steps.ask_one(&SEND, &asked).await;
        let prepared = told.expect("an answer").prepared(&SEND);
        let prepared = prepared.expect("its answer");
        send().check_prepared(&prepared).expect("what it declares");
        prepared
    };
    let first = ask(1, None).await;
    let again = ask(1, None).await;
    let other = ask(2, Some(first.clone())).await;
    let left = DropPrepared {
        project: HERE,
        key: "stay:1:s1:1".to_owned(),
        prepared: other.clone(),
    };
    let left = ActionAsked::Drop(Box::new(left));
    for _ in 0..2 {
        let told = steps.ask_one_within(&txn, &SEND, &left).await;
        assert_eq!(told.expect("an answer").dropped(&SEND), Ok(()));
    }
    let kept = drafts.lock().expect("a free lock").len();
    ([first, again, other], kept)
}

#[tokio::test]
async fn new_words_want_a_new_yes() {
    let ([first, again, other], kept) = made_ready(Fault::None).await;
    assert_eq!(first, again, "made once");
    assert_ne!(first.mark, other.mark, "another wording is another letter");
    assert_eq!(kept, 0, "nothing is left of somebody who left");
    let sender = welcome().sender.mark;
    let covers = Covers {
        people: Some(People::One {
            person: PersonMark::of(INES),
        }),
        sender: Some(sender),
        ..Covers::texts(vec![first.mark.clone()])
    };
    let run = |prepared| RunStep {
        approval: Some(Approval::issue(
            covers.clone(),
            mark(3),
            Approver::LocalOwner,
            TEST_NOW,
        )),
        prepared: Some(prepared),
        ..step("stay:1:s1:1")
    };
    assert_eq!(send().check_step(&run(first)), Ok(()));
    let refused = send().check_step(&run(other)).expect_err("nobody read it");
    assert_eq!(refused.code, "not_approved");

    let ([first, _, other], _) = made_ready(Fault::KeepsTheFirstWords).await;
    assert_eq!(first.mark, other.mark, "the fault is seen");
    let (_, kept) = made_ready(Fault::KeepsWhatIsDropped).await;
    assert_eq!(kept, 1, "the fault is seen");
}

/// Whose the letter of this step is, and which letters go with it.
async fn sent_for(fault: Fault, step: RunStep) -> (RecordRef, Option<GroupId>) {
    let database = TestDatabase::migrated([]).await;
    let db = database.app().await;
    let post = Post {
        fault,
        ..Post::default()
    };
    let sent = Arc::clone(&post.sent);
    let registry = Registry::default().module(post).module(module("search"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    let search = running.context("search");
    let steps = search.declared::<ActionDecl>(&scope);
    let run = ActionAsked::Run(Box::new(step));
    let told = steps.ask_one_within(&txn, &SEND, &run).await;
    told.expect("an answer").ran(&SEND).expect("its answer");
    let mut sent = sent.lock().expect("a free lock");
    sent.pop_first().expect("one letter").1.of
}

#[tokio::test]
async fn a_letter_of_a_campaign_goes_with_the_others() {
    let group = Some(GroupId(Uuid::from_u128(6)));
    let of_a_campaign = RunStep {
        owner: Some(letter(60)),
        group,
        ..step("stay:1:s1:1")
    };
    let sent = sent_for(Fault::None, of_a_campaign.clone()).await;
    assert_eq!(sent, (letter(7), group), "its stay with its group");
    let (_, forgotten) = sent_for(Fault::ForgetsTheGroup, of_a_campaign).await;
    assert_eq!(forgotten, None, "the fault is seen");
}

/// Whether the start names the very letter that the step sent.
async fn is_a_link_of(fault: Fault, step: RunStep) -> bool {
    let database = TestDatabase::migrated([]).await;
    let db = database.app().await;
    let post = Post {
        fault,
        ..Post::default()
    };
    let registry = Registry::default().module(post).module(module("search"));
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    let search = running.context("search");
    let stay = step.what_for.to_string();
    let run = ActionAsked::Run(Box::new(step));
    let steps = search.declared::<ActionDecl>(&scope);
    let told = steps.ask_one_within(&txn, &SEND, &run).await;
    let result = told.expect("an answer").ran(&SEND).expect("its answer");
    let StepResult::Done { record: sent, .. } = result else {
        unreachable!("it was sent, and answered {result:?}");
    };
    let letter = sent.as_ref().expect("a letter").to_string();
    let event = json!({
        "id": Uuid::from_u128(5),
        "type": "post.link.followed.v1",
        "occurred_at": "2026-03-02T09:00:00Z",
        "workspace": scope.workspace(),
        "data": { "letter": letter, "stay": stay },
    });
    let event: EventEnvelope = serde_json::from_value(event).expect("an event");
    let happened = TriggerAsked::Happened(Box::new(event));
    let starts = search.declared::<TriggerDecl>(&scope);
    let told = starts.ask_one(&FOLLOWED, &happened).await;
    let began = told.expect("an answer").happened(&FOLLOWED);
    let began = began.expect("its answer").expect("something happened");
    began.record.is_some() && began.record == sent
}

#[tokio::test]
async fn a_link_that_somebody_follows_names_the_letter_of_the_step() {
    assert!(is_a_link_of(Fault::None, step("stay:1:s2:1")).await);
    let other = is_a_link_of(Fault::NamesTheStay, step("stay:1:s2:1")).await;
    assert!(!other, "the fault is seen");
}

#[test]
fn a_build_lists_its_starts_and_steps() {
    let registry = Registry::default().module(module("search"));
    let registry = registry.module(Post::default());
    let starts = registry.said::<TriggerDecl>().into_iter();
    let starts: Vec<String> = starts
        .map(|(module, one)| format!("{module}: {}, {}", one.name, one.words))
        .collect();
    let expected = [
        "post: post.arrived, A letter arrives",
        "post: post.followed, Somebody follows a link",
    ];
    assert_eq!(starts, expected);
    let steps = registry.said::<ActionDecl>().into_iter();
    let steps: Vec<String> = steps
        .map(|(module, one)| format!("{module}: {}, {}, {:?}", one.name, one.words, one.effect))
        .collect();
    let expected = [
        "post: post.send, Send a letter, Sends",
        "post: post.forward, Forward a letter, Changes",
    ];
    assert_eq!(steps, expected);
}
