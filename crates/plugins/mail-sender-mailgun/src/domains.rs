// SPDX-License-Identifier: Apache-2.0
//! The DNS records Mailgun wants for a domain
//! (<https://documentation.mailgun.com/docs/mailgun/api-reference/send/mailgun/domains/get-v4-domains--name->).
//!
//! Shown are the records of the mails that go out: SPF and DKIM. Left out are the one for counted links, which no mail of
//! ours has, and the ones for mail that comes in, because they would take the mailboxes of the domain away.
//!
//! Every mail goes out through the domain of the account and is signed for it. So a question about another domain is
//! answered for that one, and only where a mail from the other counts as one of it.

use ever_pinler_core::contract::Answer;
use ever_pinler_mail_sender_api::{DnsRecord, DomainName, DomainState, RecordFound, RecordKind};
use ever_pinler_plugin_api::host::HostHandle;
use serde::Deserialize;

use crate::refusals::NOT_THERE;
use crate::wire::{self, read};

/// What Mailgun says of a domain.
#[derive(Debug, Deserialize)]
struct Answered {
    domain: Domain,
    #[serde(default)]
    sending_dns_records: Vec<Record>,
}

#[derive(Debug, Deserialize)]
struct Domain {
    /// `active`, `unverified` or `disabled`.
    state: String,
}

#[derive(Debug, Deserialize)]
struct Record {
    #[serde(rename = "record_type", default)]
    kind: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
    /// `valid`, or another word as long as it is not there.
    #[serde(default)]
    valid: String,
}

/// Whether Mailgun sends for a domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Standing {
    Sends,
    /// Its records are not found yet.
    Waits,
    /// Mailgun switched it off.
    SwitchedOff,
}

impl Domain {
    fn standing(&self) -> Standing {
        match self.state.as_str() {
            "active" => Standing::Sends,
            "disabled" => Standing::SwitchedOff,
            _ => Standing::Waits,
        }
    }
}

/// What Mailgun adds to every mail of a domain
/// (<https://documentation.mailgun.com/docs/mailgun/api-reference/send/mailgun/domain-tracking/get-v3-domains--name--tracking>).
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Settings {
    tracking: Tracking,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Tracking {
    unsubscribe: Switch,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Switch {
    active: bool,
}

const ADDS_A_LINE: &str = "Mailgun adds its own line to unsubscribe under every e-mail of this domain. Switch it off in the settings of the domain there: your newsletters have one already.";

/// What a person has to know when Mailgun writes a line of its own under the mails of this domain. It counts no opens and
/// no links in ours, because every call says so. This one is a setting of the domain, and no call can switch it off.
/// Without an answer nothing is said about it.
pub(crate) async fn adds_a_line(host: &HostHandle, domain: &DomainName) -> Option<&'static str> {
    let path = ["v3", "domains", domain.as_str(), "tracking"];
    let settings: Settings = read(host, &path).await.ok()??;
    let is_on = settings.tracking.unsubscribe.active;
    is_on.then_some(ADDS_A_LINE)
}

async fn answered(host: &HostHandle, domain: &DomainName) -> Answer<Option<Answered>> {
    read(host, &["v4", "domains", domain.as_str()]).await
}

/// How this domain stands. None: Mailgun does not know it in this region.
pub(crate) async fn standing(host: &HostHandle, domain: &DomainName) -> Answer<Option<Standing>> {
    let answered = answered(host, domain).await?;
    Ok(answered.map(|one| one.domain.standing()))
}

/// Whether a mail from this domain may go out through the one of the account: from the same one, and from one above it. A
/// mailbox counts `news@example.com` and a signature for `mg.example.com` as one sender (RFC 7489, 3.1.1).
pub(crate) fn is_covered(domain: &str, ours: &DomainName) -> bool {
    let Ok(domain) = DomainName::parse(&domain.to_ascii_lowercase()) else {
        return false;
    };
    let before = ours.as_str().strip_suffix(domain.as_str());
    before.is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// What a person reads who writes from a domain this connection does not send for.
pub(crate) fn outside(ours: &DomainName) -> String {
    let ours = ours.as_str();
    format!(
        "This connection to Mailgun sends for {ours}. Use a sender address of that domain or of the one above it, or connect the domain of your address at Mailgun."
    )
}

/// How the domain of the account stands, for a domain whose mails go out through it. Every other one is not verified and
/// names no record, and neither does one that Mailgun does not know: it has to be added there first.
pub(crate) async fn state(host: &HostHandle, asked: &DomainName) -> Answer<DomainState> {
    let ours = wire::domain(host)?;
    let not_there = |note: String| DomainState {
        verified: false,
        records: Vec::new(),
        note: Some(note),
    };
    if !is_covered(asked.as_str(), &ours) {
        return Ok(not_there(outside(&ours)));
    }
    let Some(found) = answered(host, &ours).await? else {
        return Ok(not_there(NOT_THERE.to_owned()));
    };
    let line = adds_a_line(host, &ours).await;
    let records = found.sending_dns_records.into_iter();
    Ok(DomainState {
        verified: found.domain.standing() == Standing::Sends,
        records: records.filter_map(Record::shown).collect(),
        note: line.map(str::to_owned),
    })
}

impl Record {
    /// The record as a person types it in. None for the one of counted links.
    fn shown(self) -> Option<DnsRecord> {
        if !self.kind.eq_ignore_ascii_case("txt") {
            return None;
        }
        Some(DnsRecord {
            kind: RecordKind::Txt,
            name: self.name,
            value: self.value,
            found: if self.valid == "valid" {
                RecordFound::Found
            } else {
                RecordFound::Missing
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mail_goes_out_through_its_domain_or_one_below_it() {
        let ours = DomainName::parse("mg.acme.example.com").expect("a domain");
        for covered in ["mg.acme.example.com", "acme.example.com", "Example.com"] {
            assert!(is_covered(covered, &ours), "{covered}");
        }
        for other in [
            "news.mg.acme.example.com",
            "cme.example.com",
            "news.acme.example.com",
            "example.org",
            "com",
            "",
        ] {
            assert!(!is_covered(other, &ours), "{other}");
        }
    }
}
