// SPDX-License-Identifier: Apache-2.0
//! What every method holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_method() {
//!     conformance::method(&ShelfBench::new()).await;
//! }
//! ```
//!
//! The bench plays the other side: it answers the questions of the method, so the suite never calls out.

use std::fmt::Debug;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{
    Answering, CheckAsked, DestinationMethod, Handoff, HandoffAsked, Method, Question, Receipt,
    ReceiptAsked, Refused, Reply, SendAsked, Serves, Standing, Talk, TargetAsked, TargetRead,
    is_named, is_served,
};

/// The other side of a method, as one case finds it.
pub trait World: Send + Sync {
    /// What it answers. What a send opens stays open for the next question.
    fn answer(&self, question: &Question) -> Reply;

    /// Whether the question changes something.
    fn changes(&self, question: &Question) -> bool;

    /// The value of a setting or a variable the manifest names a host with.
    fn setting(&self, _name: &str) -> Option<String> {
        None
    }
}

/// A task with what must come of it. A task that must fail says how.
#[derive(Debug, Clone)]
pub struct Case<Asked, Expected> {
    /// What it shows, for the message of a failure.
    pub name: &'static str,
    /// The task.
    pub asked: Asked,
    /// What comes of it.
    pub expected: Result<Expected, Failure>,
}

impl<Asked, Expected> Case<Asked, Expected> {
    /// A task the method must do.
    pub const fn new(name: &'static str, asked: Asked, expected: Expected) -> Self {
        Self {
            name,
            asked,
            expected: Ok(expected),
        }
    }

    /// A task the method must give up.
    pub const fn failing(name: &'static str, asked: Asked, failure: Failure) -> Self {
        Self {
            name,
            asked,
            expected: Err(failure),
        }
    }
}

/// The cases of every operation. A method that sends nothing has none under `sent` and `sends`.
#[derive(Debug, Clone, Default)]
pub struct Cases {
    /// Destinations to read.
    pub targets: Vec<Case<TargetAsked, TargetRead>>,
    /// Addresses a person brought back.
    pub receipts: Vec<Case<ReceiptAsked, Result<Receipt, Refused>>>,
    /// Entries to hand over.
    pub handoffs: Vec<Case<HandoffAsked, Handoff>>,
    /// Sends of an earlier try to look for.
    pub sent: Vec<Case<SendAsked, Option<Receipt>>>,
    /// Entries to send.
    pub sends: Vec<Case<SendAsked, Receipt>>,
    /// An entry with a way in the method does not send.
    pub not_sent: Option<SendAsked>,
    /// Sent entries to look after.
    pub checks: Vec<Case<CheckAsked, Standing>>,
}

/// What the suite needs of the method it tests.
pub trait Bench: Send + Sync {
    /// The manifest of its plugin.
    fn manifest(&self) -> Manifest;

    /// The method under test.
    fn method(&self) -> Arc<dyn DestinationMethod>;

    /// The other side, as every case finds it: each call gives a new one.
    fn world(&self) -> Arc<dyn World>;

    /// The cases.
    fn cases(&self) -> Cases;
}

/// Answers from the world, and stops the test at a question the method may not ask.
struct Watched<'a> {
    world: &'a dyn World,
    manifest: &'a Manifest,
    may_change: bool,
    context: String,
}

#[async_trait]
impl Answering for Watched<'_> {
    async fn answer(&self, question: &Question) -> Answer<Reply> {
        let context = &self.context;
        let is_named = is_named(self.manifest, question, |name| self.world.setting(name));
        assert!(
            is_named,
            "{context}: it asks for something its manifest does not name: {question:?}"
        );
        assert!(
            self.may_change || !self.world.changes(question),
            "{context}: it changes something outside of a send: {question:?}"
        );
        Ok(self.world.answer(question))
    }
}

/// A world where nothing answers.
struct Down;

const DOWN: &str = "The other side does not answer.";

impl World for Down {
    fn answer(&self, _: &Question) -> Reply {
        Err(CallError::retry("host_down", "no answer").person(DOWN))
    }

    fn changes(&self, _: &Question) -> bool {
        false
    }
}

/// One method in one form, with what the suite calls it with.
struct Tested<'a> {
    method: Arc<dyn DestinationMethod>,
    form: Form,
    manifest: Manifest,
    bench: &'a dyn Bench,
    call: Call,
}

/// Runs the whole suite against one method, in both forms.
pub async fn method(bench: &dyn Bench) {
    let [workspace, _] = two_workspaces();
    for (form, method) in both_forms::<dyn DestinationMethod>(bench.method()) {
        let tested = Tested {
            method,
            form,
            manifest: bench.manifest(),
            bench,
            call: call_in(&workspace),
        };
        let served = tested.it_says_what_it_serves().await;
        let cases = bench.cases();
        tested.there_is_a_case_for_everything(&served, &cases);
        tested.it_reads_the_target(&cases).await;
        tested.it_knows_its_own_receipts(&cases).await;
        tested.it_hands_the_entry_over(&cases).await;
        tested.it_finds_what_an_earlier_try_opened(&cases).await;
        tested.it_sends_what_it_says_it_sends(&cases).await;
        tested.it_sends_nothing_else(&served, &cases).await;
        tested.it_looks_after_a_sent_entry(&cases).await;
        tested.it_says_when_the_other_side_is_down(&cases).await;
    }
}

impl Tested<'_> {
    fn context(&self, operation: &str, case: &str) -> String {
        format!("{:?} {operation}, {case}", self.form)
    }

    fn watched<'w>(
        &'w self,
        world: &'w dyn World,
        operation: &str,
        case: &str,
        may_change: bool,
    ) -> Watched<'w> {
        Watched {
            world,
            manifest: &self.manifest,
            may_change,
            context: self.context(operation, case),
        }
    }

    fn talk<'w>(&'w self, watched: &'w Watched<'_>) -> Talk<'w> {
        Talk::new(&*self.method, &self.call, watched)
    }

    async fn it_says_what_it_serves(&self) -> Serves {
        let served = self.method.describe(&self.call, Nothing {}).await;
        let served = served.expect("what it serves");
        let form = self.form;
        assert!(!served.serves.is_empty(), "{form:?}: it serves nothing");
        for method in &served.sends {
            assert!(
                served.serves.contains(method),
                "{form:?}: it sends {method:?} and does not serve it"
            );
        }
        for method in Method::ALL {
            assert_eq!(
                is_served(&self.manifest, method),
                served.serves.contains(&method),
                "{form:?}: its manifest does not offer what it serves: {method:?}"
            );
        }
        let again = self.method.describe(&self.call, Nothing {}).await;
        assert_eq!(Ok(&served), again.as_ref(), "{form:?}: the same each time");
        served
    }

    fn there_is_a_case_for_everything(&self, served: &Serves, cases: &Cases) {
        let form = self.form;
        assert!(!cases.targets.is_empty(), "{form:?}: no target to read");
        assert!(!cases.checks.is_empty(), "{form:?}: no sent entry");
        for method in &served.serves {
            let mut taken = cases.receipts.iter();
            let is_taken = taken.any(|case| {
                case.asked.change.method == *method && matches!(case.expected, Ok(Ok(_)))
            });
            assert!(is_taken, "{form:?}: no receipt of {method:?}");
            let mut refused = cases.receipts.iter();
            let is_refused = refused.any(|case| {
                case.asked.change.method == *method && matches!(case.expected, Ok(Err(_)))
            });
            assert!(is_refused, "{form:?}: no refused address of {method:?}");
            let mut handed = cases.handoffs.iter();
            let is_handed = handed.any(|case| case.asked.change.method == *method);
            assert!(is_handed, "{form:?}: no handoff of {method:?}");
        }
        for method in &served.sends {
            let mut sends = cases.sends.iter();
            let is_sent =
                sends.any(|case| case.asked.change.method == *method && case.expected.is_ok());
            assert!(is_sent, "{form:?}: no send of {method:?}");
        }
    }

    async fn it_reads_the_target(&self, cases: &Cases) {
        for case in &cases.targets {
            let world = self.bench.world();
            let watched = self.watched(&*world, "read-target", case.name, false);
            let read = self.talk(&watched).read_target(&case.asked).await;
            is_as_expected(&watched.context, read, &case.expected);
        }
    }

    async fn it_knows_its_own_receipts(&self, cases: &Cases) {
        for case in &cases.receipts {
            let context = self.context("receipt", case.name);
            let taken = self.method.receipt(&self.call, case.asked.clone()).await;
            if let Ok(Err(refused)) = &taken {
                let sentence = refused.sentence.trim();
                assert!(sentence.ends_with('.'), "{context}: no sentence");
            }
            is_as_expected(&context, taken.clone(), &case.expected);
            let Ok(Ok(receipt)) = taken else { continue };
            let again = ReceiptAsked {
                url: receipt.url.clone(),
                ..case.asked.clone()
            };
            let again = self.method.receipt(&self.call, again).await;
            assert_eq!(again, Ok(Ok(receipt)), "{context}: its own address again");
        }
    }

    async fn it_hands_the_entry_over(&self, cases: &Cases) {
        for case in &cases.handoffs {
            let context = self.context("handoff", case.name);
            let handed = self.method.handoff(&self.call, case.asked.clone()).await;
            if let Ok(handoff) = &handed {
                let is_empty = handoff.steps.is_empty() && handoff.link.is_none();
                assert!(!is_empty, "{context}: nothing a person can do");
            }
            is_as_expected(&context, handed, &case.expected);
        }
    }

    async fn it_finds_what_an_earlier_try_opened(&self, cases: &Cases) {
        for case in &cases.sent {
            let world = self.bench.world();
            let watched = self.watched(&*world, "find-sent", case.name, false);
            let found = self.talk(&watched).find_sent(&case.asked).await;
            is_as_expected(&watched.context, found, &case.expected);
        }
    }

    /// What it opened is found again, so a send that was cut short never opens a second one.
    async fn it_sends_what_it_says_it_sends(&self, cases: &Cases) {
        for case in &cases.sends {
            let world = self.bench.world();
            let watched = self.watched(&*world, "send", case.name, true);
            let sent = self.talk(&watched).send(&case.asked).await;
            is_as_expected(&watched.context, sent.clone(), &case.expected);
            let Ok(receipt) = sent else { continue };
            let looking = self.watched(&*world, "find-sent", case.name, false);
            let found = self.talk(&looking).find_sent(&case.asked).await;
            assert_eq!(
                found,
                Ok(Some(receipt)),
                "{}: what it sent is not found again",
                watched.context
            );
        }
    }

    async fn it_sends_nothing_else(&self, served: &Serves, cases: &Cases) {
        let is_all_sent = served.serves.iter().all(|one| served.sends.contains(one));
        let Some(asked) = &cases.not_sent else {
            assert!(
                is_all_sent,
                "{:?}: no entry of a way in it does not send",
                self.form
            );
            return;
        };
        let world = self.bench.world();
        let watched = self.watched(&*world, "send", "a way in it does not send", false);
        let sent = self.talk(&watched).send(asked).await;
        is_as_expected(&watched.context, sent, &Err(Failure::Permanent));
    }

    async fn it_looks_after_a_sent_entry(&self, cases: &Cases) {
        for case in &cases.checks {
            let world = self.bench.world();
            let watched = self.watched(&*world, "check", case.name, false);
            let standing = self.talk(&watched).check(&case.asked).await;
            is_as_expected(&watched.context, standing, &case.expected);
        }
    }

    /// The method either does with less or gives the failure on as it is: a later try may work.
    async fn it_says_when_the_other_side_is_down(&self, cases: &Cases) {
        let world = Down;
        let name = "the other side is down";
        if let Some(case) = cases.targets.first() {
            let watched = self.watched(&world, "read-target", name, false);
            let read = self.talk(&watched).read_target(&case.asked).await;
            is_retried(&watched.context, read.err());
        }
        if let Some(case) = cases.sends.first() {
            let watched = self.watched(&world, "send", name, false);
            let sent = self.talk(&watched).send(&case.asked).await;
            assert!(sent.is_err(), "{}: it sent nothing", watched.context);
            is_retried(&watched.context, sent.err());
            let looking = self.watched(&world, "find-sent", name, false);
            let found = self.talk(&looking).find_sent(&case.asked).await;
            assert!(found.is_err(), "{}: it cannot know", looking.context);
            is_retried(&looking.context, found.err());
        }
        if let Some(case) = cases.checks.first() {
            let watched = self.watched(&world, "check", name, false);
            let standing = self.talk(&watched).check(&case.asked).await;
            is_retried(&watched.context, standing.err());
        }
    }
}

fn is_retried(context: &str, error: Option<CallError>) {
    let Some(error) = error else { return };
    assert_eq!(error.kind, Failure::Retry, "{context}: {error}");
    assert!(
        error.person.is_some(),
        "{context}: no sentence for a person"
    );
}

/// Compares, and stops with the reason when the talk itself was ended.
fn is_as_expected<T: Debug + PartialEq>(
    context: &str,
    came: Answer<T>,
    expected: &Result<T, Failure>,
) {
    match (came, expected) {
        (Ok(came), Ok(expected)) => assert_eq!(&came, expected, "{context}"),
        (Err(error), Err(failure)) => {
            let stopped = matches!(&*error.code, "asked_twice" | "too_many_questions");
            assert!(!stopped, "{context}: {error}");
            assert_eq!(error.kind, *failure, "{context}: {error}");
            assert!(
                error.person.is_some(),
                "{context}: no sentence for a person"
            );
        }
        (Err(error), Ok(_)) => panic!("{context}: it failed: {error}"),
        (Ok(came), Err(failure)) => {
            panic!("{context}: it must fail with {failure:?} and answered {came:?}")
        }
    }
}
