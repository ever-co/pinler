// SPDX-License-Identifier: Apache-2.0
//! Mail kept in memory, for tests of everything that sends a message.
//!
//! [`FakeMail`] takes a message the way a mail provider does: it refuses what the contract refuses, knows the senders
//! `installation` and `alerts`, and answers a test's [`NextAnswer`] once, as a mail server would. What it took stays in
//! [`FakeMail::kept`]. It sends nothing anywhere, so a build that holds it opens nothing.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_mail_api::failure::codes;
use ever_pinler_mail_api::{
    Address, Mail, MailFailure, Message, MessageId, SenderName, SenderState, Sent, Stage,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// What the made-up server does with the next message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextAnswer {
    /// 451 to the sender: try later.
    Busy,
    /// 550 to every recipient.
    Refuse,
    /// 550 to this recipient, the others take it.
    RefuseRecipient(Address),
    /// 535 to the login.
    RefuseLogin,
    /// The message is taken and the answer never comes.
    LoseAnswer,
}

/// A message the fake took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// The `From` of its sender.
    pub from: &'static str,
    /// The message as the caller wrote it.
    pub message: Message,
    /// Its id, given or made.
    pub message_id: MessageId,
    /// The recipients that took it.
    pub accepted: Vec<Address>,
}

/// The `From` of each sender the fake knows.
const SENDERS: [(SenderName, &str); 2] = [
    (SenderName::INSTALLATION, "Pinler <mail@example.com>"),
    (SenderName::ALERTS, "Pinler alerts <alerts@example.com>"),
];

#[derive(Default)]
struct State {
    kept: Vec<Kept>,
    next: Option<NextAnswer>,
    made_ids: u64,
}

struct Inner {
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
}

/// Mail in memory. A copy shares the same messages.
#[derive(Clone)]
pub struct FakeMail(Arc<Inner>);

impl FakeMail {
    /// An empty mailbox on this clock, which decides whether a caller still waits.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self(Arc::new(Inner {
            clock,
            state: Mutex::new(State::default()),
        }))
    }

    /// Everything it took, in order.
    #[must_use]
    pub fn kept(&self) -> Vec<Kept> {
        self.state().kept.clone()
    }

    /// What the made-up server does with the next message. After it, every message is taken again.
    pub fn answer_next(&self, answer: NextAnswer) {
        self.state().next = Some(answer);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn take(&self, from: &'static str, message: Message) -> Answer<Sent> {
        let mut state = self.state();
        let next = state.next.take();
        let refused = match &next {
            Some(NextAnswer::RefuseRecipient(refused)) => vec![refused.clone()],
            _ => Vec::new(),
        };
        let (rejected, accepted): (Vec<Address>, Vec<Address>) = message
            .to
            .iter()
            .cloned()
            .partition(|to| refused.contains(to));
        let failure = match next {
            Some(NextAnswer::Busy) => Some(server_said(
                Stage::Envelope,
                451,
                Failure::Retry,
                codes::SERVER_BUSY,
            )),
            Some(NextAnswer::RefuseLogin) => Some(server_said(
                Stage::Auth,
                535,
                Failure::Halt,
                codes::LOGIN_REFUSED,
            )),
            Some(NextAnswer::Refuse) => Some(refusal()),
            _ if accepted.is_empty() => Some(refusal()),
            _ => None,
        };
        if let Some(failure) = failure {
            return Err(failure);
        }
        state.made_ids += 1;
        let made = MessageId::new(&state.made_ids.to_string(), "mail.fake.test");
        let made =
            made.map_err(|error| CallError::permanent(codes::BAD_MESSAGE, error.to_string()))?;
        let message_id = message.message_id.clone().unwrap_or(made);
        state.kept.push(Kept {
            from,
            message,
            message_id: message_id.clone(),
            accepted: accepted.clone(),
        });
        if next == Some(NextAnswer::LoseAnswer) {
            let lost = MailFailure::at(Stage::Connection, None);
            return Err(CallError::answer_lost(lost.details()));
        }
        Ok(Sent {
            message_id,
            accepted,
            rejected,
        })
    }
}

fn server_said(stage: Stage, reply: u16, kind: Failure, code: &'static str) -> CallError {
    MailFailure::at(stage, Some(reply)).error(kind, code)
}

fn refusal() -> CallError {
    server_said(Stage::Envelope, 550, Failure::Permanent, codes::REFUSED)
}

fn from_of(sender: &SenderName) -> Answer<&'static str> {
    let mut senders = SENDERS.iter();
    let found = senders.find(|(name, _)| name == sender);
    found.map(|(_, from)| *from).ok_or_else(|| {
        let log = format!("no sender {sender} is set up");
        CallError::permanent(codes::UNKNOWN_SENDER, log)
    })
}

#[async_trait]
impl Mail for FakeMail {
    async fn send(&self, call: &Call, message: Message) -> Answer<Sent> {
        message.check()?;
        let from = from_of(&message.sender)?;
        if call.deadline <= self.0.clock.now() {
            let log = "the caller stopped waiting before anything was sent";
            return Err(CallError::retry(codes::DEADLINE_PASSED, log));
        }
        self.take(from, message)
    }

    async fn senders(&self, _: &Call, _: Nothing) -> Answer<Vec<SenderState>> {
        let states = SENDERS.iter().map(|(name, _)| SenderState {
            name: name.clone(),
            ready: true,
            problem: None,
        });
        Ok(states.collect())
    }
}

/// The plugin around a [`FakeMail`].
#[derive(Clone)]
pub struct MailFake(pub FakeMail);

#[async_trait]
impl Plugin for MailFake {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.mail.fake"),
            "Made-up mail",
            "Keeps every message in memory, for tests.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn Mail>()
        .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        let fake = self.0.clone();
        registrar.provide::<dyn Mail>(move |_| Ok(Arc::new(fake.clone())));
    }
}
