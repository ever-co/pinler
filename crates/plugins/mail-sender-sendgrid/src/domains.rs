// SPDX-License-Identifier: Apache-2.0
//! The DNS records SendGrid wants for a domain
//! (<https://www.twilio.com/docs/sendgrid/api-reference/domain-authentication/list-all-authenticated-domains>).

use std::collections::BTreeMap;

use ever_pinler_core::contract::Answer;
use ever_pinler_mail_sender_api::{DnsRecord, DomainName, DomainState, RecordFound, RecordKind};
use ever_pinler_plugin_api::host::HostHandle;
use serde::Deserialize;
use serde_json::Value;

use crate::wire::read_domains;

#[derive(Debug, Deserialize)]
struct Domain {
    #[serde(rename = "domain")]
    name: String,
    #[serde(default)]
    valid: bool,
    /// Its records by names of SendGrid's own. Which ones there are depends on who keeps the signing key.
    #[serde(default)]
    dns: BTreeMap<String, Value>,
}

#[derive(Debug, Deserialize)]
struct Record {
    #[serde(default)]
    valid: bool,
    #[serde(rename = "type")]
    kind: String,
    host: String,
    data: String,
}

/// The domains it sends for.
pub(crate) async fn verified(host: &HostHandle) -> Answer<Vec<String>> {
    let all: Vec<Domain> = read_domains(host, &[]).await?;
    let valid = all.into_iter().filter(|one| one.valid);
    Ok(valid.map(|one| one.name).collect())
}

/// What SendGrid says of this domain. One it does not know is not verified and names no record: it has to be added there
/// first. The same domain can stand there twice, for two places its bounces go to. Then one that is verified counts.
pub(crate) async fn state(host: &HostHandle, domain: &DomainName) -> Answer<DomainState> {
    let name = domain.as_str();
    let mut found: Vec<Domain> = read_domains(host, &[("domain", name)]).await?;
    found.retain(|one| one.name.eq_ignore_ascii_case(name));
    let verified = found.iter().find(|one| one.valid);
    let Some(one) = verified.or_else(|| found.first()) else {
        return Ok(DomainState {
            verified: false,
            records: Vec::new(),
            note: None,
        });
    };
    Ok(DomainState {
        verified: one.valid,
        records: one.dns.values().filter_map(record).collect(),
        note: None,
    })
}

/// One record. None for one of another form.
fn record(value: &Value) -> Option<DnsRecord> {
    let read = Record::deserialize(value).ok()?;
    let data = read.data.trim_end_matches('.');
    let (kind, value) = match read.kind.to_ascii_lowercase().as_str() {
        "cname" => (RecordKind::Cname, data.to_owned()),
        "txt" => (RecordKind::Txt, read.data),
        // SendGrid names no place in the line. There is one such record, so any will do.
        "mx" => (RecordKind::Mx, format!("10 {data}")),
        _ => return None,
    };
    Some(DnsRecord {
        kind,
        name: read.host,
        value,
        found: if read.valid {
            RecordFound::Found
        } else {
            RecordFound::Missing
        },
    })
}
