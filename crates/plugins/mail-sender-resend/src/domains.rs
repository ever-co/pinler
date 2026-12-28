// SPDX-License-Identifier: Apache-2.0
//! The DNS records Resend wants for a domain (<https://resend.com/docs/api-reference/domains/get-domain>).

use ever_pinler_core::contract::Answer;
use ever_pinler_mail_sender_api::{DnsRecord, DomainName, DomainState, RecordFound, RecordKind};
use ever_pinler_plugin_api::host::HostHandle;
use serde::Deserialize;

use crate::wire::read;

/// How many domains stand on one page of the list, the most Resend gives.
const PAGE: &str = "100";
/// How many pages are read. An account with more domains than that is asked for no longer.
const MOST_PAGES: usize = 10;
/// How many domains a check names.
const MOST_NAMED: usize = 3;
/// The one state that says yes, of a domain and of a record.
const VERIFIED: &str = "verified";

#[derive(Debug, Deserialize)]
struct Listed {
    #[serde(default)]
    has_more: bool,
    data: Vec<ListedDomain>,
}

#[derive(Debug, Deserialize)]
struct ListedDomain {
    id: String,
    name: String,
    #[serde(default)]
    status: String,
}

#[derive(Debug, Deserialize)]
struct Domain {
    #[serde(default)]
    status: String,
    #[serde(default)]
    records: Vec<Wanted>,
    #[serde(default)]
    open_tracking: bool,
    #[serde(default)]
    click_tracking: bool,
}

/// A record in the words of Resend.
#[derive(Debug, Deserialize)]
struct Wanted {
    /// What it is for: `SPF`, `DKIM`, or something that sending does not need.
    record: String,
    /// Its name, without the part of the domain that is registered.
    name: String,
    #[serde(rename = "type")]
    kind: String,
    value: String,
    #[serde(default)]
    priority: Option<u32>,
    #[serde(default)]
    status: String,
}

/// What Resend says of this domain. One it does not know is not verified and names no record: it has to be added there
/// first.
pub(crate) async fn state(host: &HostHandle, domain: &DomainName) -> Answer<DomainState> {
    let Some(id) = id_of(host, domain).await? else {
        return Ok(DomainState {
            verified: false,
            records: Vec::new(),
            note: None,
        });
    };
    let one: Domain = read(host, &["domains", &id], &[]).await?;
    let for_sending = |wanted: &&Wanted| ["SPF", "DKIM"].contains(&wanted.record.as_str());
    let wanted = one.records.iter().filter(for_sending);
    Ok(DomainState {
        verified: one.status == VERIFIED,
        records: wanted.filter_map(|one| one.as_record(domain)).collect(),
        note: one.counts(domain.as_str()),
    })
}

/// What a person reads about the first domains it sends for: their names, and what Resend counts in their mails. None:
/// there is no such domain.
pub(crate) async fn verified(host: &HostHandle) -> Answer<Option<String>> {
    let listed = page(host, None).await?;
    let is_ready = |one: &ListedDomain| one.status == VERIFIED && is_name(&one.name);
    let ready: Vec<ListedDomain> = listed.data.into_iter().filter(is_ready).collect();
    let first = ready.get(..MOST_NAMED).unwrap_or(&ready);
    if first.is_empty() {
        return Ok(None);
    }
    let names: Vec<&str> = first.iter().map(|one| one.name.as_str()).collect();
    let mut said = vec![format!("Resend sends for {}.", names.join(", "))];
    for listed in first {
        // Without an answer nothing is said about it.
        let one: Answer<Domain> = read(host, &["domains", &listed.id], &[]).await;
        said.extend(one.ok().and_then(|one| one.counts(&listed.name)));
    }
    Ok(Some(said.join(" ")))
}

impl Domain {
    /// What a person has to know when Resend counts who opens the mails of this domain or who follows a link. Both are
    /// settings of the domain, and no call can switch them off for a mail.
    fn counts(&self, name: &str) -> Option<String> {
        let what = match (self.open_tracking, self.click_tracking) {
            (true, true) => "counts opens and changes the links",
            (true, false) => "counts opens",
            (false, true) => "changes the links",
            (false, false) => return None,
        };
        Some(format!(
            "Resend {what} in your e-mails from {name}. Switch that off in the settings of the domain there."
        ))
    }
}

fn is_name(text: &str) -> bool {
    DomainName::parse(&text.to_ascii_lowercase()).is_ok()
}

async fn id_of(host: &HostHandle, domain: &DomainName) -> Answer<Option<String>> {
    let mut after: Option<String> = None;
    for _ in 0..MOST_PAGES {
        let listed = page(host, after.as_deref()).await?;
        let is_it = |one: &&ListedDomain| one.name.eq_ignore_ascii_case(domain.as_str());
        if let Some(found) = listed.data.iter().find(is_it) {
            return Ok(Some(found.id.clone()));
        }
        after = listed.data.last().map(|one| one.id.clone());
        if !listed.has_more || after.is_none() {
            return Ok(None);
        }
    }
    Ok(None)
}

async fn page(host: &HostHandle, after: Option<&str>) -> Answer<Listed> {
    let mut query = vec![("limit", PAGE)];
    query.extend(after.map(|id| ("after", id)));
    read(host, &["domains"], &query).await
}

impl Wanted {
    /// The record as the seam knows it. None for a kind it does not know.
    fn as_record(&self, domain: &DomainName) -> Option<DnsRecord> {
        let kind = match self.kind.as_str() {
            "TXT" => RecordKind::Txt,
            "CNAME" => RecordKind::Cname,
            "MX" => RecordKind::Mx,
            _ => return None,
        };
        let value = match (kind, self.priority) {
            (RecordKind::Mx, Some(place)) => format!("{place} {}", self.value),
            _ => self.value.clone(),
        };
        let found = if self.status == VERIFIED {
            RecordFound::Found
        } else {
            RecordFound::Missing
        };
        Some(DnsRecord {
            kind,
            name: whole_name(&self.name, domain.as_str()),
            value,
            found,
        })
    }
}

/// The whole name of a record. Resend leaves out what is registered: for `news.example.com` it writes `send.news`.
fn whole_name(name: &str, domain: &str) -> String {
    let name = name.trim_end_matches('.');
    let ends_with = |part: &str| {
        name.strip_suffix(part)
            .is_some_and(|rest| rest.ends_with('.'))
    };
    if ends_with(domain) {
        return name.to_owned();
    }
    // The longest beginning of the domain that the name ends with, and what is missing after it.
    let dots: Vec<usize> = domain.match_indices('.').map(|(place, _)| place).collect();
    let cuts = dots.into_iter().rev().map(|place| domain.split_at(place));
    let mut fitting = cuts.filter(|(beginning, _)| ends_with(beginning));
    fitting.next().map_or_else(
        || format!("{name}.{domain}"),
        |(_, missing)| format!("{name}{missing}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_has_its_whole_name() {
        for (name, domain, whole) in [
            ("send", "example.com", "send.example.com"),
            ("send.news", "news.example.com", "send.news.example.com"),
            (
                "resend._domainkey.a.b",
                "a.b.example.com",
                "resend._domainkey.a.b.example.com",
            ),
            (
                "send.news.example.com",
                "news.example.com",
                "send.news.example.com",
            ),
            ("send.example.com.", "example.com", "send.example.com"),
            // A domain whose first word is the word of the record.
            ("send", "send.example", "send.send.example"),
            ("send.send", "send.example.com", "send.send.example.com"),
        ] {
            assert_eq!(whole_name(name, domain), whole, "{name} at {domain}");
        }
    }
}
