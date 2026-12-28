// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `receivers.send@1` holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn a_step_tells_once() {
//!     conformance::telling_once(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any receiver.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Call, Contract};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, Transactions, call_in, two_workspaces};

use super::fake::{NewReceiver, WaitingEvent};
use crate::{
    AskReceivers, KEY_LENGTH, PersonDetail, ReceiverId, ReceiverLine, ReceiverState, ReceiversSend,
    TellReceiver, ToldReceiver, WORDS_LENGTH,
};

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait Bench: Transactions {
    /// The service under test.
    fn service(&self) -> Arc<dyn ReceiversSend>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Adds a receiver, as a person does it on the page.
    async fn add_receiver(&self, workspace: &Workspace, receiver: NewReceiver) -> ReceiverId;

    /// What waits for the receivers of a workspace because a step told them, the oldest first.
    async fn waiting(&self, workspace: &Workspace) -> Vec<WaitingEvent>;
}

const SHOP: &str = "shop.example";

/// A project of Acme, with what the steps below need.
struct Desk<'a, B> {
    bench: &'a B,
    service: Arc<dyn ReceiversSend>,
    acme: Workspace,
    birch: Workspace,
    project: ProjectId,
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, birch] = two_workspaces();
        let project = bench.add_project(&acme).await;
        Self {
            bench,
            service: bench.service(),
            acme,
            birch,
            project,
        }
    }

    async fn shop(&self) -> ReceiverId {
        let shop = NewReceiver::at(SHOP, &[self.project]);
        self.bench.add_receiver(&self.acme, shop).await
    }

    fn step(&self, receiver: ReceiverId) -> TellReceiver {
        let automation = ModuleId::from_static("automation");
        let stay = RecordKind::from_static("enrolment");
        TellReceiver {
            key: "automation:1:2".to_owned(),
            project: self.project,
            receiver,
            record: RecordRef::new(automation, stay, CountedIds::nth(0x57A)),
            contact: Some(ContactId(CountedIds::nth(0xADA))),
            words: "Came to the end of the welcome".to_owned(),
        }
    }

    async fn tell_as(&self, call: &Call, tell: TellReceiver) -> Result<ToldReceiver, Problem> {
        let workspace = call.scope().expect("a workspace").workspace();
        let transaction = self.bench.begin(workspace).await;
        let told = self.service.tell(call, &transaction, tell).await;
        self.bench.keep(transaction).await;
        told.expect("an answer")
    }

    async fn tell(&self, tell: TellReceiver) -> Result<ToldReceiver, Problem> {
        self.tell_as(&call_in(&self.acme), tell).await
    }

    async fn lines(&self, workspace: &Workspace, project: ProjectId) -> Vec<ReceiverLine> {
        let ask = AskReceivers { project };
        let lines = self.service.receivers(&call_in(workspace), ask).await;
        lines.expect("the receivers")
    }
}

/// One key is one event, whoever repeats it, and it holds what the step said.
pub async fn telling_once(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let step = desk.step(desk.shop().await);
    let first = desk.tell(step.clone()).await.expect("told");
    assert!(!first.was_there);
    let again = TellReceiver {
        words: "Something else".to_owned(),
        ..step.clone()
    };
    let second = desk.tell(again).await.expect("told before");
    assert_eq!((second.send, second.was_there), (first.send, true));
    let waiting = bench.waiting(&desk.acme).await;
    let expected = WaitingEvent {
        send: first.send,
        told: step.clone(),
    };
    assert_eq!(waiting, [expected]);

    let other = TellReceiver {
        key: "automation:1:3".to_owned(),
        contact: None,
        words: "  Two lines\nof words  ".to_owned(),
        ..step
    };
    let other = desk.tell(other).await.expect("told");
    assert!(!other.was_there && other.send != first.send);
    let waiting = bench.waiting(&desk.acme).await;
    assert_eq!(waiting.len(), 2);
    assert_eq!(waiting[1].told.words, "Two lines\nof words");
    assert_eq!(waiting[1].told.contact, None);
}

/// It leaves with the change of its caller or not at all, and a call that was undone can be made again.
pub async fn undoing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let step = desk.step(desk.shop().await);
    let transaction = bench.begin(desk.acme.id).await;
    let call = call_in(&desk.acme);
    let told = desk.service.tell(&call, &transaction, step.clone()).await;
    told.expect("an answer").expect("told");
    bench.undo(transaction).await;
    assert_eq!(bench.waiting(&desk.acme).await, []);
    let told = desk.tell(step).await.expect("told");
    assert!(!told.was_there);
    assert_eq!(bench.waiting(&desk.acme).await.len(), 1);
}

/// Whatever the state of a receiver, the event waits for it: what happens in a pause is not lost.
pub async fn waiting_in_every_state(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let states = [
        ReceiverState::New,
        ReceiverState::Works,
        ReceiverState::Down,
        ReceiverState::Paused,
        ReceiverState::Off,
    ];
    for (number, state) in states.into_iter().enumerate() {
        let receiver = NewReceiver {
            state,
            ..NewReceiver::at(&format!("shop-{number}.example"), &[desk.project])
        };
        let receiver = bench.add_receiver(&desk.acme, receiver).await;
        let step = TellReceiver {
            key: format!("automation:state:{number}"),
            ..desk.step(receiver)
        };
        desk.tell(step).await.expect("told");
        assert_eq!(
            bench.waiting(&desk.acme).await.len(),
            number + 1,
            "{state:?}"
        );
    }
}

/// A receiver of another project or another workspace is not there, in the same words as one that never was.
pub async fn keeping_apart(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let elsewhere = bench.add_project(&desk.acme).await;
    let theirs = bench.add_project(&desk.birch).await;
    let shop = desk.shop().await;
    let theirs_receiver = NewReceiver::at("birch.example", &[theirs]);
    let theirs_receiver = bench.add_receiver(&desk.birch, theirs_receiver).await;
    let of_all = NewReceiver {
        projects: None,
        ..NewReceiver::at("all.example", &[])
    };
    let of_all = bench.add_receiver(&desk.acme, of_all).await;

    let other_project = TellReceiver {
        project: elsewhere,
        ..desk.step(shop)
    };
    let nobody = ReceiverId(CountedIds::nth(0xBAD));
    for step in [other_project, desk.step(theirs_receiver), desk.step(nobody)] {
        let refused = desk.tell(step).await.expect_err("not found");
        let words = (refused.status, refused.message.as_str());
        assert_eq!(words, (404, "Receiver was not found."));
    }
    assert_eq!(bench.waiting(&desk.acme).await, []);
    assert_eq!(bench.waiting(&desk.birch).await, []);

    let hosts = |lines: Vec<ReceiverLine>| -> Vec<(ReceiverId, String)> {
        lines.into_iter().map(|line| (line.id, line.host)).collect()
    };
    let all = (of_all, "all.example".to_owned());
    let own = [all.clone(), (shop, SHOP.to_owned())];
    assert_eq!(hosts(desk.lines(&desk.acme, desk.project).await), own);
    assert_eq!(hosts(desk.lines(&desk.acme, elsewhere).await), [all]);
    assert_eq!(hosts(desk.lines(&desk.birch, desk.project).await), []);

    let step = desk.step(shop);
    desk.tell(step.clone()).await.expect("told");
    let same_key = TellReceiver {
        project: theirs,
        receiver: theirs_receiver,
        ..step
    };
    let told = desk.tell_as(&call_in(&desk.birch), same_key).await;
    assert!(
        !told.expect("told").was_there,
        "a key belongs to its workspace"
    );
}

/// A step that breaks a rule is refused, and nothing waits.
pub async fn refusing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let step = desk.step(desk.shop().await);
    let long = TellReceiver {
        words: "w".repeat(WORDS_LENGTH + 1),
        ..step.clone()
    };
    let refused = desk.tell(long).await.expect_err("too long");
    assert_eq!(
        (refused.status, refused.message.as_str()),
        (400, "Check the step.")
    );
    let errors: Vec<_> = refused
        .errors
        .iter()
        .map(|one| (one.path.as_str(), one.message.as_str()))
        .collect();
    assert_eq!(errors, [("words", "must have at most 1000 characters")]);
    for key in [String::new(), "k".repeat(KEY_LENGTH + 1)] {
        let transaction = bench.begin(desk.acme.id).await;
        let wrong = TellReceiver {
            key,
            ..step.clone()
        };
        let refused = desk
            .service
            .tell(&call_in(&desk.acme), &transaction, wrong)
            .await;
        assert_eq!(
            refused.expect_err("a mistake of the caller").code,
            "wrong_key"
        );
        bench.undo(transaction).await;
    }
    assert_eq!(bench.waiting(&desk.acme).await, []);
    let longest = TellReceiver {
        key: "k".repeat(KEY_LENGTH),
        words: format!("  {}  ", "w".repeat(WORDS_LENGTH)),
        ..step
    };
    desk.tell(longest).await.expect("just short enough");
}

/// A page can say what a step gives away: the host, what it gets about a person, and how it is.
pub async fn listing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let receiver = NewReceiver {
        details: vec![
            PersonDetail::Tags,
            PersonDetail::Email,
            PersonDetail::FirstName,
        ],
        state: ReceiverState::Paused,
        ..NewReceiver::at(SHOP, &[desk.project])
    };
    let id = bench.add_receiver(&desk.acme, receiver).await;
    let expected = ReceiverLine {
        id,
        host: SHOP.to_owned(),
        details: vec![
            PersonDetail::Email,
            PersonDetail::FirstName,
            PersonDetail::Tags,
        ],
        state: ReceiverState::Paused,
    };
    assert_eq!(
        desk.lines(&desk.acme, desk.project).await,
        std::slice::from_ref(&expected)
    );

    let endpoint = <dyn ReceiversSend as Contract>::endpoint(bench.service());
    let remote = <dyn ReceiversSend as Contract>::remote(endpoint);
    let ask = AskReceivers {
        project: desk.project,
    };
    let lines = remote.receivers(&call_in(&desk.acme), ask).await;
    assert_eq!(lines, Ok(vec![expected]), "the same behind its JSON form");
}
