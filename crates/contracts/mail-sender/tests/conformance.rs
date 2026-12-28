// SPDX-License-Identifier: Apache-2.0
//! The made-up service keeps the rules of a mail service, and the suite notices one that does not.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::secret::Secret;
use ever_pinler_mail_api::{Address, MessageId};
use ever_pinler_mail_sender_api::fake::{FakeSender, NextAnswer, Signer, Told, ToldReport};
use ever_pinler_mail_sender_api::testing::{
    Arrived, Bench, FaultyRequest, ServiceAnswer, TellAbout, ToldKind, conformance,
};
use ever_pinler_mail_sender_api::{
    CallbackProof, CallbackRead, DnsRecord, DomainAsk, DomainName, DomainState, FindAsk, Found,
    LookUp, MailSender, Outgoing, RawRequest, RecordFound, RecordKind, Repeats, ReportId,
    ReportKind, SenderDescription, SentMail, Stream,
};
use ever_pinler_mailbox_api::{Content, Head, IncomingMail, MailKey, MailText, SenderProof};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::Bytes;
use ever_pinler_plugin_api::{Capability, HostRule, TcpRule, Version};
use ever_pinler_test_utils::{TEST_NOW, test_clock};

/// What the wrapper does wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    Nothing,
    StreamTwice,
    OwnNumberUnsaid,
    SubjectCut,
    AlwaysHtml,
    LargeIsSent,
    OneStream,
    NotReachedIsFinal,
    NoPause,
    HaltWithoutSentence,
    SendsAgain,
    KeyForgotten,
    NotSentForAll,
    MissingRecordFound,
    AnyProof,
    ReportsWithoutOneId,
    OneMarkForAll,
    MarkMadeUp,
    OpenIsDelivered,
    BodyInTheError,
    PauseMadeUp,
    OtherValueMadeUp,
    OtherValueUnsaid,
    ConnectionWithoutServer,
    ConnectionBesideHttp,
}

/// The made-up service with one fault.
#[derive(Clone)]
struct Faulty {
    fake: FakeSender,
    fault: Fault,
}

impl Faulty {
    const fn has(&self, fault: Fault) -> bool {
        self.fault as u8 == fault as u8
    }

    fn arrived(&self) -> Vec<Arrived> {
        let as_arrived = |(mail, sent): (Outgoing, SentMail)| Arrived {
            to: vec![mail.to.as_str().to_owned()],
            subject: if self.has(Fault::SubjectCut) {
                mail.subject.chars().take(100).collect()
            } else {
                mail.subject
            },
            html: if self.has(Fault::AlwaysHtml) {
                Some(mail.html.unwrap_or_default())
            } else {
                mail.html
            },
            text: mail.text,
            headers: mail
                .headers
                .into_iter()
                .map(|one| (one.name, one.value))
                .collect(),
            message_id: sent.message_id.as_str().to_owned(),
            stream: if self.has(Fault::OneStream) {
                Stream::Service
            } else {
                mail.stream
            },
        };
        self.fake.taken().into_iter().map(as_arrived).collect()
    }

    fn worse(&self, error: CallError) -> CallError {
        let mut error = error;
        if self.has(Fault::NotReachedIsFinal) && error.code == "not_reached" {
            error = CallError::permanent("not_reached", error.log);
        }
        if self.has(Fault::NoPause) {
            error.wait_seconds = None;
        }
        if self.has(Fault::PauseMadeUp) && error.kind == Failure::Retry {
            error.wait_seconds = Some(60);
        }
        if self.has(Fault::HaltWithoutSentence) {
            error.person = None;
        }
        error
    }

    async fn send_once(&self, call: &Call, mail: Outgoing) -> Answer<SentMail> {
        if self.has(Fault::KeyForgotten) {
            let mut other = mail;
            let number = self.fake.calls();
            let key = format!("{}-{number}", other.key.as_str());
            other.key = key.try_into().expect("a key");
            return self.fake.send(call, other).await;
        }
        self.fake.send(call, mail).await
    }
}

#[async_trait]
impl MailSender for Faulty {
    async fn describe(&self, call: &Call, input: Nothing) -> Answer<SenderDescription> {
        let mut description = self.fake.describe(call, input).await?;
        if self.has(Fault::StreamTwice) {
            description.streams.push(Stream::Bulk);
        }
        Ok(description)
    }

    async fn domain(&self, call: &Call, ask: DomainAsk) -> Answer<DomainState> {
        let mut state = self.fake.domain(call, ask).await?;
        if self.has(Fault::OtherValueUnsaid) {
            state.records.pop();
        }
        if self.has(Fault::MissingRecordFound) {
            for record in &mut state.records {
                record.found = RecordFound::Found;
            }
        }
        Ok(state)
    }

    async fn send(&self, call: &Call, mail: Outgoing) -> Answer<SentMail> {
        let mut mail = mail;
        let can = self.fake.describe(call, Nothing {}).await?;
        if self.has(Fault::LargeIsSent) && mail.bytes() > can.largest_mail {
            "cut".clone_into(&mut mail.text);
        }
        let first = self.send_once(call, mail.clone()).await;
        let answer = match first {
            Err(error) if self.has(Fault::SendsAgain) && error.code == CallError::ANSWER_LOST => {
                self.fake.send(call, mail).await
            }
            other => other,
        };
        let mut sent = answer.map_err(|error| self.worse(error))?;
        if self.has(Fault::OwnNumberUnsaid) {
            sent.message_id = MessageId::new("other", "example.com").expect("a number");
        }
        Ok(sent)
    }

    async fn find(&self, call: &Call, ask: FindAsk) -> Answer<Found> {
        if self.has(Fault::NotSentForAll) {
            return Ok(Found::NotSent);
        }
        self.fake.find(call, ask).await
    }

    async fn read_callback(&self, call: &Call, request: RawRequest) -> Answer<CallbackRead> {
        let mut request = request;
        if self.has(Fault::AnyProof) {
            request = self.fake.signer().request(&request.body.0, TEST_NOW);
        }
        let body = String::from_utf8_lossy(&request.body.0).into_owned();
        if self.has(Fault::OpenIsDelivered) && body.contains("opened") {
            let told = body.replace("opened", "delivered");
            request = self.fake.signer().request(told.as_bytes(), TEST_NOW);
        }
        let read = self.fake.read_callback(call, request).await;
        if self.has(Fault::BodyInTheError) {
            return read
                .map_err(|error| CallError::permanent("callback_refused", error.log + &body));
        }
        let mut read = read?;
        if self.has(Fault::ReportsWithoutOneId) {
            let number = self.fake.taken().len() + read.reports.len();
            let again = std::time::Instant::now();
            for report in &mut read.reports {
                let id = format!("{number}-{again:?}");
                report.id = ReportId::new(id).expect("an id");
            }
        }
        if self.has(Fault::OneMarkForAll) {
            read.counts_once = ReportId::new("the same").ok();
        }
        if self.has(Fault::MarkMadeUp) {
            let now = std::time::Instant::now();
            read.counts_once = ReportId::new(format!("{now:?}")).ok();
        }
        Ok(read)
    }
}

/// What the bench says of the service beside its description.
#[derive(Clone, Copy)]
struct Says {
    pauses: bool,
    other_values: bool,
}

const EVERYTHING: Says = Says {
    pauses: true,
    other_values: true,
};

/// A service that says neither how long to wait nor what else stands in the place of a record.
const LITTLE: Says = Says {
    pauses: false,
    other_values: false,
};

struct FakeBench(Faulty, Says);

fn bench(can: impl FnOnce(&mut SenderDescription), fault: Fault) -> FakeBench {
    bench_that(EVERYTHING, can, fault)
}

fn bench_that(says: Says, can: impl FnOnce(&mut SenderDescription), fault: Fault) -> FakeBench {
    let clock = Arc::new(test_clock());
    let mut description = SenderDescription {
        streams: vec![Stream::Service, Stream::Bulk],
        reports: ReportKind::ALL.to_vec(),
        callback: Some(CallbackProof::Signed { window_minutes: 5 }),
        repeats: Repeats::Safe { hours: 24 },
        look_up: LookUp::Finds {
            sure_after_minutes: 0,
        },
        takes_mail_in: true,
        keeps_message_id: true,
        largest_mail: 100_000,
        most_a_second: None,
        most_a_day: None,
        checks_domains: true,
    };
    can(&mut description);
    let fake = FakeSender::with(description, clock);
    let mut wanted = records();
    if !says.other_values && fault != Fault::OtherValueMadeUp {
        wanted.records.pop();
    }
    fake.set_domain(domain(), wanted);
    FakeBench(Faulty { fake, fault }, says)
}

fn domain() -> DomainName {
    DomainName::parse("news.example.com").expect("a domain")
}

fn records() -> DomainState {
    let record = |name: &str, found| DnsRecord {
        kind: RecordKind::Txt,
        name: format!("{name}.news.example.com"),
        value: "v=1".to_owned(),
        found,
    };
    let value = Some("v=2".to_owned());
    DomainState {
        verified: false,
        records: vec![
            record("s1._domainkey", RecordFound::Found),
            record("_dmarc", RecordFound::Missing),
            record("bounce", RecordFound::OtherValue { value }),
        ],
        note: None,
    }
}

fn incoming() -> IncomingMail {
    IncomingMail {
        head: Head {
            key: MailKey::new("in-1").expect("a key"),
            number: MessageId::new("in-1", "example.com").ok(),
            answers: Vec::new(),
            from: Address::parse("cy@example.com").ok(),
            recipients: Address::parse("news@example.com").into_iter().collect(),
            at: TEST_NOW,
            automatic: None,
            sender_proof: SenderProof::Proven,
        },
        content: Content::Text(MailText {
            subject: "Re: News of March".to_owned(),
            text: Some("Thank you.".to_owned()),
            ..MailText::default()
        }),
    }
}

impl FakeBench {
    fn told(&self, about: TellAbout<'_>) -> Vec<u8> {
        let fake = &self.0.fake;
        let word = match about.kind {
            ToldKind::Report(kind) => {
                let word = serde_json::to_value(kind).expect("a word");
                word.as_str().expect("a word").to_owned()
            }
            ToldKind::Opened => "opened".to_owned(),
            ToldKind::Unknown => "queued".to_owned(),
            ToldKind::MailIn => {
                let request = fake.request(&[Told::Mail(Box::new(incoming()))]);
                return request.body.0;
            }
            ToldKind::Unreadable => return b"{ this is".to_vec(),
        };
        let report = ToldReport {
            id: format!("r-{word}"),
            what: word,
            mail: about.mail.service_id.as_str().to_owned(),
            key: None,
            code: None,
            gave_up: false,
            at: TEST_NOW,
        };
        fake.request(&[Told::Report(report)]).body.0
    }

    fn sends(&self, kind: ToldKind) -> bool {
        let can = self.0.fake.description();
        let is_possible = kind != ToldKind::MailIn || can.takes_mail_in;
        can.callback.is_some() && is_possible
    }
}

impl Bench for FakeBench {
    fn sender(&self) -> Arc<dyn MailSender> {
        Arc::new(self.0.clone())
    }

    fn manifest(&self) -> Manifest {
        let id = ever_pinler_core::name::PluginId::from_static("ever.mail-sender.fake");
        let manifest = Manifest::plugin(id, "Made-up mail", "Keeps mails.", Version::new(0, 1, 0))
            .provides::<dyn MailSender>();
        let host = HostRule::Named("api.example.com".into());
        let ways = match self.0.fault {
            Fault::ConnectionWithoutServer => vec![Capability::Tcp(Vec::new())],
            Fault::ConnectionBesideHttp => {
                let ports = Vec::new();
                let rule = TcpRule {
                    host: host.clone(),
                    ports,
                };
                vec![Capability::Http(vec![host]), Capability::Tcp(vec![rule])]
            }
            _ => return manifest.fake(),
        };
        let secrets = Capability::Secrets(vec!["key".into()]);
        ways.into_iter()
            .fold(manifest.capability(secrets), Manifest::capability)
    }

    fn next(&self, answer: ServiceAnswer) -> bool {
        let next = match answer {
            ServiceAnswer::NotReached => NextAnswer::Refuse {
                code: "not_reached",
                wait_seconds: None,
            },
            ServiceAnswer::Code(code, wait_seconds) => {
                assert!(
                    self.1.pauses || wait_seconds.is_none(),
                    "a pause it never asks for"
                );
                NextAnswer::Refuse { code, wait_seconds }
            }
            ServiceAnswer::LoseAnswer => NextAnswer::LoseAnswer,
        };
        self.0.fake.next(next);
        true
    }

    fn arrived(&self) -> Vec<Arrived> {
        self.0.arrived()
    }

    fn calls(&self) -> usize {
        self.0.fake.calls()
    }

    fn asks_for_pauses(&self) -> bool {
        self.1.pauses
    }

    fn tells_other_values(&self) -> bool {
        self.1.other_values
    }

    fn domain(&self) -> Option<DomainName> {
        self.0.fake.description().checks_domains.then(domain)
    }

    fn request(&self, about: TellAbout<'_>) -> Option<RawRequest> {
        if !self.sends(about.kind) {
            return None;
        }
        let body = self.told(about);
        Some(self.0.fake.signer().request(&body, about.at))
    }

    fn broken(&self, about: TellAbout<'_>, fault: FaultyRequest) -> Option<RawRequest> {
        let mut request = self.request(about)?;
        let signer = self.0.fake.signer();
        let is_signed = matches!(signer.proof, CallbackProof::Signed { .. });
        match fault {
            FaultyRequest::ChangedByte if is_signed => request.body.0.push(b' '),
            FaultyRequest::ChangedByte => return None,
            FaultyRequest::MissingHeader => drop(request.headers.pop()),
            FaultyRequest::OtherSecret => {
                let secret = Secret::new("another-word");
                let Bytes(body) = request.body;
                request = Signer { secret, ..signer }.request(&body, about.at);
            }
        }
        Some(request)
    }

    fn secrets(&self) -> Vec<String> {
        vec![self.0.fake.signer().secret.reveal().to_owned()]
    }
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    conformance::sender(&bench(|_| {}, Fault::Nothing)).await;
}

#[tokio::test]
async fn a_service_that_can_little_passes_the_suite() {
    let little = |can: &mut SenderDescription| {
        can.streams = vec![Stream::Service];
        can.reports = Vec::new();
        can.callback = None;
        can.repeats = Repeats::NotSafe;
        can.look_up = LookUp::CannotSay;
        can.takes_mail_in = false;
        can.keeps_message_id = false;
        can.checks_domains = false;
    };
    conformance::sender(&bench(little, Fault::Nothing)).await;
}

#[tokio::test]
async fn a_service_that_proves_with_a_password_passes_the_suite() {
    let password = |can: &mut SenderDescription| can.callback = Some(CallbackProof::SharedSecret);
    conformance::sender(&bench(password, Fault::Nothing)).await;
}

#[tokio::test]
async fn a_service_that_names_no_pause_and_no_other_value_passes_the_suite() {
    conformance::sender(&bench_that(LITTLE, |_| {}, Fault::Nothing)).await;
}

async fn failed(says: Says, fault: Fault) -> bool {
    let bench = bench_that(says, |_| {}, fault);
    let run = tokio::spawn(async move { conformance::sender(&bench).await });
    run.await.is_err()
}

#[tokio::test]
async fn the_suite_notices_what_a_service_never_said() {
    for fault in [Fault::PauseMadeUp, Fault::OtherValueMadeUp] {
        assert!(failed(LITTLE, fault).await, "{fault:?} is not noticed");
    }
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let faults = [
        Fault::StreamTwice,
        Fault::OwnNumberUnsaid,
        Fault::SubjectCut,
        Fault::AlwaysHtml,
        Fault::LargeIsSent,
        Fault::OneStream,
        Fault::NotReachedIsFinal,
        Fault::NoPause,
        Fault::HaltWithoutSentence,
        Fault::SendsAgain,
        Fault::KeyForgotten,
        Fault::NotSentForAll,
        Fault::MissingRecordFound,
        Fault::AnyProof,
        Fault::ReportsWithoutOneId,
        Fault::OneMarkForAll,
        Fault::MarkMadeUp,
        Fault::OpenIsDelivered,
        Fault::BodyInTheError,
        Fault::OtherValueUnsaid,
        Fault::ConnectionWithoutServer,
        Fault::ConnectionBesideHttp,
    ];
    for fault in faults {
        assert!(failed(EVERYTHING, fault).await, "{fault:?} is not noticed");
    }
}
