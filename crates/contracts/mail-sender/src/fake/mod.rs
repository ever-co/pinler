// SPDX-License-Identifier: Apache-2.0
//! A made-up mail service, for tests and the demo.
//!
//! It keeps every mail it takes and sends none. A test says what the service does with the next mail, lets it lose an
//! answer, and gets the requests the service would send: a report of each kind, an open, a mail somebody wrote. A copy
//! shares the same state. The plugin `mail-sender-fake` offers it to a running server.

mod request;
mod sign;

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::secret::Secret;
use ever_pinler_mail_api::MessageId;

pub use self::request::{Told, ToldReport};
pub use self::sign::{SIGNATURE_HEADER, Signer, TIME_HEADER, USER};
use crate::failure::{Meaning, codes, failed, meaning_of};
use crate::{
    CallbackProof, CallbackRead, DomainAsk, DomainName, DomainState, FindAsk, Found, LookUp,
    MailSender, Outgoing, RawRequest, Repeats, ReportKind, SenderDescription, SentMail, ServiceId,
    Stream,
};

/// What the service does with the next mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextAnswer {
    /// It does not take the mail, with this code of the seam. For a code that is worth another try, `wait_seconds` is how
    /// long it asks to wait.
    Refuse {
        /// The code.
        code: &'static str,
        /// The pause.
        wait_seconds: Option<u64>,
    },
    /// It takes the mail, and its answer is lost.
    LoseAnswer,
}

struct State {
    description: SenderDescription,
    next: VecDeque<NextAnswer>,
    taken: Vec<(Outgoing, SentMail)>,
    calls: usize,
    domains: BTreeMap<DomainName, DomainState>,
}

/// The made-up service. A copy shares the same state.
#[derive(Clone)]
pub struct FakeSender {
    state: Arc<Mutex<State>>,
    clock: Arc<dyn Clock>,
    secret: Secret,
}

impl FakeSender {
    /// A service that can do everything, and signs its requests.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self::with(able(), clock)
    }

    /// A service that can do this.
    #[must_use]
    pub fn with(description: SenderDescription, clock: Arc<dyn Clock>) -> Self {
        let state = State {
            description,
            next: VecDeque::new(),
            taken: Vec::new(),
            calls: 0,
            domains: BTreeMap::new(),
        };
        Self {
            state: Arc::new(Mutex::new(state)),
            clock,
            secret: Secret::new("made-up-signing-word"),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What it can do.
    #[must_use]
    pub fn description(&self) -> SenderDescription {
        self.state().description.clone()
    }

    /// What the service does with the next mail. Several stand in a line. After them it takes every mail again.
    pub fn next(&self, answer: NextAnswer) {
        self.state().next.push_back(answer);
    }

    /// The mails it took, with what it answered or would have.
    #[must_use]
    pub fn taken(&self) -> Vec<(Outgoing, SentMail)> {
        self.state().taken.clone()
    }

    /// How often it was asked to send, whether it took the mail or not.
    #[must_use]
    pub fn calls(&self) -> usize {
        self.state().calls
    }

    /// What it says of a domain from now on.
    pub fn set_domain(&self, domain: DomainName, state: DomainState) {
        self.state().domains.insert(domain, state);
    }

    /// What proves its requests. A service without requests signs like one that has some.
    #[must_use]
    pub fn signer(&self) -> Signer {
        let window_minutes = crate::proof::CALLBACK_WINDOW_MINUTES;
        let proof = self.state().description.callback;
        Signer {
            proof: proof.unwrap_or(CallbackProof::Signed { window_minutes }),
            secret: self.secret.clone(),
        }
    }

    /// The request the service would send now about these.
    #[must_use]
    pub fn request(&self, told: &[Told]) -> RawRequest {
        self.signer()
            .request(&request::body(told), self.clock.now())
    }
}

/// What a service can do that can do everything.
fn able() -> SenderDescription {
    SenderDescription {
        streams: vec![Stream::Service, Stream::Bulk],
        reports: ReportKind::ALL.to_vec(),
        callback: Some(CallbackProof::Signed {
            window_minutes: crate::proof::CALLBACK_WINDOW_MINUTES,
        }),
        repeats: Repeats::Safe { hours: 24 },
        look_up: LookUp::Finds {
            sure_after_minutes: 0,
        },
        takes_mail_in: true,
        keeps_message_id: true,
        largest_mail: 10 * 1024 * 1024,
        most_a_second: Some(10),
        most_a_day: None,
        checks_domains: true,
    }
}

impl State {
    fn known(&self, mail: &Outgoing) -> Option<SentMail> {
        let is_safe = matches!(self.description.repeats, Repeats::Safe { .. });
        let mut taken = self.taken.iter().filter(|_| is_safe);
        let found = taken.find(|(one, _)| one.key == mail.key);
        found.map(|(_, sent)| sent.clone())
    }

    fn take(&mut self, mail: Outgoing) -> Answer<SentMail> {
        if let Some(sent) = self.known(&mail) {
            return Ok(sent);
        }
        let number = self.taken.len() + 1;
        let broken = |_| CallError::permanent(codes::MESSAGE_REFUSED, "the fake counts wrong");
        let service_id = ServiceId::new(format!("fake-{number}")).map_err(broken)?;
        let message_id = if self.description.keeps_message_id {
            mail.message_id.clone()
        } else {
            let own = MessageId::new(&format!("fake-{number}"), "service.example.com");
            own.unwrap_or_else(|_| mail.message_id.clone())
        };
        let sent = SentMail {
            service_id,
            message_id,
        };
        self.taken.push((mail, sent.clone()));
        Ok(sent)
    }
}

/// The sentence for a person after a code that stops the sender.
fn sentence_for(code: &str) -> Option<&'static str> {
    match code {
        codes::LOGIN_REFUSED => Some("The service refused the key. Enter it again."),
        codes::ACCOUNT_STOPPED => Some("The service stopped this account. Ask its support."),
        codes::DOMAIN_NOT_VERIFIED => Some("The service does not send for this domain yet."),
        codes::OUT_OF_CREDIT => Some("The account has no credit left. Add some at the service."),
        codes::SERVER_NOT_USABLE => {
            Some("The server offers no encryption. Mail is not sent without it.")
        }
        _ => None,
    }
}

fn refusal(code: &'static str, wait_seconds: Option<u64>) -> CallError {
    let error = failed(code, "the fake was told to refuse");
    let error = match sentence_for(code) {
        Some(sentence) => error.person(sentence),
        None => error,
    };
    match wait_seconds.filter(|_| meaning_of(code) == Some(Meaning::TryAgain)) {
        Some(seconds) => error.wait(seconds),
        None => error,
    }
}

#[async_trait]
impl MailSender for FakeSender {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SenderDescription> {
        Ok(self.state().description.clone())
    }

    async fn domain(&self, _: &Call, ask: DomainAsk) -> Answer<DomainState> {
        let state = self.state();
        let nothing_wanted = DomainState {
            verified: true,
            records: Vec::new(),
            note: None,
        };
        let known = state.domains.get(&ask.domain).cloned();
        let known = known.filter(|_| state.description.checks_domains);
        Ok(known.unwrap_or(nothing_wanted))
    }

    async fn send(&self, _: &Call, mail: Outgoing) -> Answer<SentMail> {
        let mut state = self.state();
        mail.check(&state.description)?;
        state.calls += 1;
        match state.next.pop_front() {
            Some(NextAnswer::Refuse { code, wait_seconds }) => Err(refusal(code, wait_seconds)),
            Some(NextAnswer::LoseAnswer) => {
                state.take(mail)?;
                Err(CallError::answer_lost("the fake lost the answer"))
            }
            None => state.take(mail),
        }
    }

    async fn find(&self, _: &Call, ask: FindAsk) -> Answer<Found> {
        let state = self.state();
        if state.description.look_up == LookUp::CannotSay {
            return Ok(Found::CannotSay);
        }
        let found = state.taken.iter().find(|(mail, _)| mail.key == ask.key);
        Ok(found.map_or(Found::NotSent, |(_, sent)| Found::Sent(sent.clone())))
    }

    async fn read_callback(&self, _: &Call, request: RawRequest) -> Answer<CallbackRead> {
        let takes_mail_in = self.state().description.takes_mail_in;
        request.fits(takes_mail_in)?;
        self.signer().check(&request, self.clock.now())?;
        request::read(&request.body.0, takes_mail_in)
    }
}
