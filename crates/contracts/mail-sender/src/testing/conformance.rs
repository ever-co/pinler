// SPDX-License-Identifier: Apache-2.0
//! What every mail service holds to, in 24 cases and in both forms.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_mail_service() {
//!     conformance::sender(&RecordedBench::new()).await;
//! }
//! ```

use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_core::capability::{Capability, HostRule, TcpRule};
use ever_pinler_core::contract::{Answer, Call, Contract, Nothing};
use ever_pinler_mail_api::{Address, MessageId};
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_test_utils::{call_in, two_workspaces};

use super::bench::Bench;
use super::{requests, sending};
use crate::{
    DomainAsk, MailSender, Outgoing, RecordFound, SendKey, SenderDescription, SenderLine, SentMail,
    Stream, description_problems,
};

/// The one who gets the mails of the suite.
pub(super) const TO: &str = "bo.larsen@example.com";

/// One run of the suite.
pub(super) struct Run<'a> {
    pub(super) bench: &'a dyn Bench,
    pub(super) sender: Arc<dyn MailSender>,
    pub(super) can: SenderDescription,
    pub(super) form: Form,
    number: Mutex<u32>,
    said: Mutex<Vec<String>>,
}

pub(super) fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

/// Runs the whole suite against one service, in both forms.
pub async fn sender(bench: &dyn Bench) {
    it_declares_what_it_needs(bench);
    for (form, sender) in both_forms::<dyn MailSender>(bench.sender()) {
        let description = sender.describe(&call(), Nothing {}).await;
        let run = Run {
            bench,
            can: description.expect("a description"),
            sender,
            form,
            number: Mutex::new(0),
            said: Mutex::new(Vec::new()),
        };
        it_describes_itself(&run);
        sending::all(&run).await;
        it_says_what_a_domain_needs(&run).await;
        requests::all(&run).await;
        nothing_it_said_holds_a_secret(&run);
    }
}

impl Run<'_> {
    /// A mail with a key and a number of its own.
    pub(super) fn mail(&self) -> Outgoing {
        let mut number = self.number.lock().unwrap_or_else(PoisonError::into_inner);
        *number += 1;
        let name = format!("suite-{:?}-{number}", self.form);
        let address = |text| Address::parse(text).expect("an address");
        Outgoing {
            key: SendKey::parse(name.as_str()).expect("a key"),
            message_id: MessageId::new(&name, "example.com").expect("a number"),
            from: SenderLine {
                name: Some("Ada".to_owned()),
                address: address("news@example.com"),
            },
            to: address(TO),
            reply_to: None,
            subject: "News of March".to_owned(),
            text: "One line.".to_owned(),
            html: None,
            headers: Vec::new(),
            stream: self.can.streams.first().copied().unwrap_or(Stream::Service),
        }
    }

    /// Hands a mail over and remembers what was said.
    pub(super) async fn send(&self, mail: Outgoing) -> Answer<SentMail> {
        let answer = self.sender.send(&call(), mail).await;
        self.heard(&answer);
        answer
    }

    /// Remembers an answer or an error, for the last case.
    pub(super) fn heard<T: std::fmt::Debug>(&self, answer: &Answer<T>) {
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        said.push(format!("{answer:?}"));
    }

    /// Hands a mail over that the service takes.
    pub(super) async fn sent(&self, mail: Outgoing) -> SentMail {
        let answer = self.send(mail).await;
        answer.unwrap_or_else(|error| panic!("{:?}: the mail is taken: {error:?}", self.form))
    }
}

/// Case 1.
fn it_describes_itself(run: &Run<'_>) {
    let problems = description_problems(&run.can);
    assert!(
        problems.is_empty(),
        "{:?}: the description contradicts itself: {problems:?}",
        run.form
    );
}

/// Case 2. A plugin may fill the seam for mailboxes too, because both are one account.
fn it_declares_what_it_needs(bench: &dyn Bench) {
    let manifest = bench.manifest();
    let mine = <dyn MailSender as Contract>::CONTRACT;
    let filled: Vec<String> = manifest
        .provides
        .iter()
        .map(|one| one.contract.to_string())
        .collect();
    assert!(filled.contains(&mine.to_string()), "it fills {mine}");
    let is_known = |name: &String| [mine.to_string(), "mailbox@1".to_owned()].contains(name);
    assert!(filled.iter().all(is_known), "it fills more: {filled:?}");
    if manifest.fake {
        return;
    }
    let leads_out = |one: &&Capability| matches!(one, Capability::Http(_) | Capability::Tcp(_));
    let ways: Vec<&Capability> = manifest.capabilities.iter().filter(leads_out).collect();
    assert!(!ways.is_empty(), "it has a way to the service");
    let names_servers = |way: &&Capability| names_servers(way);
    assert!(
        ways.iter().all(names_servers),
        "it names the servers of the service"
    );
    let reads_secrets =
        |one: &Capability| matches!(one, Capability::Secrets(names) if !names.is_empty());
    assert!(
        manifest.capabilities.iter().any(reads_secrets),
        "it marks the fields that are secret"
    );
}

/// Whether a way out says where it leads. A connection names its ports as well, and never leads to the site of a project.
fn names_servers(way: &Capability) -> bool {
    let is_a_site =
        |host: &HostRule| matches!(host, HostRule::ProjectSite | HostRule::PrivateSiteWhen(_));
    let is_a_server = |rule: &TcpRule| !rule.ports.is_empty() && !is_a_site(&rule.host);
    match way {
        Capability::Http(hosts) => !hosts.is_empty(),
        Capability::Tcp(rules) => !rules.is_empty() && rules.iter().all(is_a_server),
        _ => false,
    }
}

/// Case 20.
async fn it_says_what_a_domain_needs(run: &Run<'_>) {
    let form = run.form;
    let Some(domain) = run.bench.domain() else {
        assert!(
            !run.can.checks_domains,
            "{form:?}: the bench names a domain"
        );
        return;
    };
    let answer = run.sender.domain(&call(), DomainAsk { domain }).await;
    run.heard(&answer);
    let state = answer.expect("what the domain needs");
    assert!(!state.verified, "{form:?}: a record is missing");
    let has = |wanted: fn(&RecordFound) -> bool| state.records.iter().any(|one| wanted(&one.found));
    assert!(has(|one| *one == RecordFound::Found), "{form:?}: found");
    assert!(has(|one| *one == RecordFound::Missing), "{form:?}: missing");
    let is_other = |one: &RecordFound| matches!(one, RecordFound::OtherValue { .. });
    assert_eq!(
        has(is_other),
        run.bench.tells_other_values(),
        "{form:?}: another value is told by a service that knows it, and by no other"
    );
    for record in &state.records {
        let is_written = !record.name.is_empty() && !record.value.is_empty();
        assert!(is_written, "{form:?}: a record has a name and a value");
    }
}

/// The end of case 24.
fn nothing_it_said_holds_a_secret(run: &Run<'_>) {
    let said = run.said.lock().unwrap_or_else(PoisonError::into_inner);
    let mut hidden = run.bench.secrets();
    hidden.push(TO.to_owned());
    for (place, text) in said.iter().enumerate() {
        let is_there = hidden.iter().any(|word| text.contains(word.as_str()));
        assert!(
            !is_there,
            "{:?}: answer {place} holds a secret or an address",
            run.form
        );
    }
}
