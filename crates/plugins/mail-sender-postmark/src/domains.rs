// SPDX-License-Identifier: Apache-2.0
//! The DNS records Postmark wants for a domain (<https://postmarkapp.com/developer/api/domains-api>).
//!
//! It names two: the key its mails are signed with, and the name its bounces come back to. It asks for no SPF record any
//! more. Its "verified" stays there when a record is taken away later, so the sender looks at the records itself as well.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_mail_sender_api::{DnsRecord, DomainName, DomainState, RecordFound, RecordKind};
use ever_pinler_mail_service::{ask, read_json};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::Method;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::wire::{Token, request, unread};

/// How many domains stand on one page of the list, the most Postmark gives.
const PAGE: usize = 500;
/// How many pages are read. An account with more domains than that is asked for no longer.
const MOST_PAGES: usize = 10;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Listed {
    #[serde(default)]
    domains: Vec<ListedDomain>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ListedDomain {
    #[serde(rename = "ID")]
    id: u64,
    name: String,
}

/// One domain with its records.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Domain {
    #[serde(rename = "DKIMVerified")]
    key_is_there: bool,
    #[serde(rename = "DKIMHost")]
    key_name: Option<String>,
    #[serde(rename = "DKIMTextValue")]
    key_value: Option<String>,
    #[serde(rename = "DKIMPendingHost")]
    next_key_name: Option<String>,
    #[serde(rename = "DKIMPendingTextValue")]
    next_key_value: Option<String>,
    #[serde(rename = "ReturnPathDomain")]
    return_name: Option<String>,
    #[serde(rename = "ReturnPathDomainCNAMEValue")]
    return_value: Option<String>,
    #[serde(rename = "ReturnPathDomainVerified")]
    return_is_there: bool,
}

/// What Postmark says of this domain. One it does not know is not verified and names no record: it has to be added there
/// first.
pub(crate) async fn state(host: &HostHandle, domain: &DomainName) -> Answer<DomainState> {
    let Some(id) = id_of(host, domain).await? else {
        return Ok(DomainState {
            verified: false,
            records: Vec::new(),
            note: None,
        });
    };
    let one: Domain = read(host, &["domains", &id.to_string()], &[]).await?;
    Ok(DomainState {
        verified: one.key_is_there,
        records: one.records(),
        note: None,
    })
}

async fn id_of(host: &HostHandle, domain: &DomainName) -> Answer<Option<u64>> {
    for page in 0..MOST_PAGES {
        let (count, offset) = (PAGE.to_string(), (page * PAGE).to_string());
        let query = [("count", count.as_str()), ("offset", offset.as_str())];
        let listed: Listed = read(host, &["domains"], &query).await?;
        let is_it = |one: &&ListedDomain| one.name.eq_ignore_ascii_case(domain.as_str());
        if let Some(found) = listed.domains.iter().find(is_it) {
            return Ok(Some(found.id));
        }
        if listed.domains.len() < PAGE {
            return Ok(None);
        }
    }
    Ok(None)
}

async fn read<T: DeserializeOwned>(
    host: &HostHandle,
    path: &[&str],
    query: &[(&str, &str)],
) -> Answer<T> {
    let asked = request(host, Token::Account, Method::Get, path, query)?;
    let answer = ask(host, asked).await?;
    if !answer.is_success() {
        return Err(unread(&answer));
    }
    let log = "Postmark: an answer about a domain that cannot be read";
    read_json(&answer).ok_or_else(|| CallError::permanent("unreadable_answer", log))
}

impl Domain {
    fn records(self) -> Vec<DnsRecord> {
        let found = |is_there| {
            if is_there {
                RecordFound::Found
            } else {
                RecordFound::Missing
            }
        };
        let record = |kind, name: Option<String>, value: Option<String>, is_there| DnsRecord {
            kind,
            name: name.unwrap_or_default(),
            value: value.unwrap_or_default(),
            found: found(is_there),
        };
        let wanted = [
            record(
                RecordKind::Txt,
                self.key_name,
                self.key_value,
                self.key_is_there,
            ),
            // A key that is to take the place of the first one. It moves up as soon as Postmark finds it.
            record(
                RecordKind::Txt,
                self.next_key_name,
                self.next_key_value,
                false,
            ),
            record(
                RecordKind::Cname,
                self.return_name,
                self.return_value,
                self.return_is_there,
            ),
        ];
        let is_wanted = |one: &DnsRecord| !one.name.is_empty() && !one.value.is_empty();
        wanted.into_iter().filter(is_wanted).collect()
    }
}
