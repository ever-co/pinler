// SPDX-License-Identifier: Apache-2.0
//! The plugin in front of a played mail server, as the bench of the suite. The connection between them is given, so the
//! same bench stands before a server in memory and before one with sockets and certificates.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_mail_api::Address;
use ever_pinler_mail_sender_api::testing::{
    Arrived, Bench, FaultyRequest, ServiceAnswer, TellAbout,
};
use ever_pinler_mail_sender_api::{DomainName, MailSender, Outgoing, RawRequest, Stream};
use ever_pinler_mail_service::testing::read_whole;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::Reason;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_api::wire::Wires;
use ever_pinler_plugin_mail_sender_smtp::{
    KEY_HEADER, PLUGIN_ID, STREAM_HEADER, Smtp, SmtpSender, fields,
};
use ever_pinler_smtp_talk::Step;
use ever_pinler_smtp_talk::testing::{Does, PlayedServer, Received};
use ever_pinler_test_utils::test_clock;

pub(crate) const HOST: &str = "mail.test";
pub(crate) const USER: &str = "ada";
pub(crate) const PASSWORD: &str = "made-up-password";

/// An account at a played server, over a given connection.
pub(crate) struct SmtpBench {
    pub(crate) server: PlayedServer,
    wires: Arc<dyn Wires>,
    encryption: &'static str,
}

impl SmtpBench {
    /// `encryption` is what a person typed: `start` or `later`.
    pub(crate) fn new(
        server: PlayedServer,
        wires: Arc<dyn Wires>,
        encryption: &'static str,
    ) -> Self {
        Self {
            server,
            wires,
            encryption,
        }
    }

    /// The account of this bench as the plugin sees it.
    pub(crate) fn handle(&self) -> HostHandle {
        let account = [
            (fields::HOST, HOST),
            (fields::PORT, ""),
            (fields::ENCRYPTION, self.encryption),
            (fields::USER, USER),
            (fields::PASSWORD, PASSWORD),
        ];
        let builder = HostHandle::builder(PLUGIN_ID, Arc::new(test_clock()));
        let builder = builder.credentials(account);
        builder.wires(Arc::clone(&self.wires)).build()
    }
}

/// What the server does to say what stands behind a code. None for what no mail server says.
fn said(code: &str, encryption: &str) -> Option<Does> {
    let does = match code {
        "server_busy" => Does::Says(Step::End, "451 4.3.0 try again later"),
        "too_many_requests" => Does::Says(Step::End, "421 4.7.28 too fast"),
        "message_refused" => Does::Says(Step::End, "554 5.6.0 not this one"),
        "recipient_refused" => Does::Says(Step::Recipient, "550 5.1.1 nobody of this name"),
        "login_refused" => Does::Says(Step::SignIn, "535 5.7.8 not you"),
        "account_stopped" => Does::Says(Step::End, "550 5.1.8 no more from you"),
        "domain_not_verified" => Does::Says(Step::Sender, "550 5.7.1 not yours"),
        "server_not_usable" if encryption == "later" => {
            Does::Says(Step::Encryption, "502 5.5.1 not here")
        }
        _ => return None,
    };
    Some(does)
}

impl Bench for SmtpBench {
    fn sender(&self) -> Arc<dyn MailSender> {
        Arc::new(SmtpSender::new(self.handle()))
    }

    fn manifest(&self) -> Manifest {
        Smtp.manifest()
    }

    fn next(&self, answer: ServiceAnswer) -> bool {
        let does = match answer {
            ServiceAnswer::NotReached => Some(Does::NotOpen(Reason::ConnectionRefused)),
            ServiceAnswer::LoseAnswer => Some(Does::Ends(Step::End)),
            ServiceAnswer::Code(code, _) => said(code, self.encryption),
        };
        let Some(does) = does else {
            return false;
        };
        self.server.next(does);
        true
    }

    fn arrived(&self) -> Vec<Arrived> {
        self.server.received().iter().map(arrived).collect()
    }

    fn calls(&self) -> usize {
        self.server.conversations()
    }

    fn asks_for_pauses(&self) -> bool {
        false
    }

    fn domain(&self) -> Option<DomainName> {
        None
    }

    fn request(&self, _: TellAbout<'_>) -> Option<RawRequest> {
        None
    }

    fn broken(&self, _: TellAbout<'_>, _: FaultyRequest) -> Option<RawRequest> {
        None
    }

    fn secrets(&self) -> Vec<String> {
        let packed = STANDARD.encode(format!("\0{USER}\0{PASSWORD}"));
        vec![PASSWORD.to_owned(), STANDARD.encode(PASSWORD), packed]
    }
}

/// The value of the one header with this name.
pub(crate) fn header(arrived: &Arrived, name: &str) -> String {
    let values = arrived.headers.iter().filter(|(one, _)| one == name);
    let values: Vec<&String> = values.map(|(_, value)| value).collect();
    assert_eq!(values.len(), 1, "{name} stands once");
    values[0].clone()
}

fn arrived(received: &Received) -> Arrived {
    let mut arrived = read_whole(&received.mail);
    arrived.to.clone_from(&received.to);
    if header(&arrived, STREAM_HEADER) == "bulk" {
        arrived.stream = Stream::Bulk;
    }
    assert!(received.was_encrypted, "a mail never goes openly");
    assert_ne!(header(&arrived, KEY_HEADER), "");
    arrived
}

/// A mail to many under this key, with a line that holds one dot.
pub(crate) fn mail(key: &str) -> Outgoing {
    let mut mail = ever_pinler_mail_service::testing::mail(key);
    mail.from.address = Address::parse("ada@news.example.com").expect("an address");
    "One line.\n.\nA line after a dot.".clone_into(&mut mail.text);
    mail.stream = Stream::Bulk;
    mail
}
