// SPDX-License-Identifier: Apache-2.0
//! The DNS records Amazon SES wants for a domain
//! (<https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_GetEmailIdentity.html>).
//!
//! SES names the parts and not the records, so they are put together here as its pages say: three aliases for the
//! signature (<https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_DkimAttributes.html>), and two records when the
//! domain has a sender address of its own (<https://docs.aws.amazon.com/ses/latest/dg/mail-from.html>).

use ever_pinler_core::contract::Answer;
use ever_pinler_mail_sender_api::{DnsRecord, DomainName, DomainState, RecordFound, RecordKind};
use ever_pinler_plugin_api::host::HostHandle;
use serde::Deserialize;

use crate::account;
use crate::regions::Region;
use crate::wire::read;

/// The state of a part whose records SES found.
const SUCCESS: &str = "SUCCESS";
/// Where the keys of a signature stand when SES names no other place.
const USUAL_ZONE: &str = "dkim.amazonses.com";
/// A signature with a key of the account itself. SES knows its name and not what stands in its record.
const OWN_KEY: &str = "EXTERNAL";

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Identity {
    verified_for_sending_status: bool,
    dkim_attributes: Option<Dkim>,
    mail_from_attributes: Option<MailFrom>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Dkim {
    status: String,
    tokens: Vec<String>,
    signing_hosted_zone: Option<String>,
    signing_attributes_origin: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct MailFrom {
    mail_from_domain: Option<String>,
    mail_from_domain_status: String,
}

/// What SES says of this domain. One it does not know is not verified and names no record: it has to be added there
/// first.
pub(crate) async fn state(host: &HostHandle, domain: &DomainName) -> Answer<DomainState> {
    let region = account::read(host)?.region;
    let found: Option<Identity> = read(host, &["identities", domain.as_str()]).await?;
    let identity = found.unwrap_or_default();
    let signature = identity.dkim_attributes.unwrap_or_default();
    let sender = identity.mail_from_attributes.unwrap_or_default();
    let mut records = signature.records(domain.as_str());
    records.extend(sender.records(region));
    Ok(DomainState {
        verified: identity.verified_for_sending_status,
        records,
        note: None,
    })
}

fn found(status: &str) -> RecordFound {
    if status == SUCCESS {
        RecordFound::Found
    } else {
        RecordFound::Missing
    }
}

impl Dkim {
    fn records(&self, domain: &str) -> Vec<DnsRecord> {
        if self.signing_attributes_origin == OWN_KEY {
            return Vec::new();
        }
        let zone = self.signing_hosted_zone.as_deref().unwrap_or(USUAL_ZONE);
        let alias = |token: &String| DnsRecord {
            kind: RecordKind::Cname,
            name: format!("{token}._domainkey.{domain}"),
            value: format!("{token}.{zone}"),
            found: found(&self.status),
        };
        self.tokens.iter().map(alias).collect()
    }
}

impl MailFrom {
    fn records(&self, region: Region) -> Vec<DnsRecord> {
        let Some(name) = self.mail_from_domain.as_deref() else {
            return Vec::new();
        };
        let exchange = format!("10 {}", region.feedback_host());
        let senders = "v=spf1 include:amazonses.com ~all".to_owned();
        let record = |(kind, value)| DnsRecord {
            kind,
            name: name.to_owned(),
            value,
            found: found(&self.mail_from_domain_status),
        };
        [(RecordKind::Mx, exchange), (RecordKind::Txt, senders)]
            .map(record)
            .to_vec()
    }
}
