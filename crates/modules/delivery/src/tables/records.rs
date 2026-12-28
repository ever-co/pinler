// SPDX-License-Identifier: Apache-2.0
//! The DNS records of a domain as a row keeps them. They are words of this module, so that a change of the contract with the
//! mail services does not change what older rows have to look like.

use ever_pinler_mail_sender_api::{DnsRecord, RecordFound, RecordKind};
use sea_orm::FromJsonQueryResult;
use serde::{Deserialize, Serialize};

/// The records that are wanted, with what the last look found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Records(pub(crate) Vec<Record>);

/// One of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Record {
    pub(crate) shows: Shows,
    pub(crate) kind: Kind,
    /// Its whole name, such as `s1._domainkey.example.com`.
    pub(crate) name: String,
    /// The value it has to have.
    pub(crate) wanted: String,
    pub(crate) state: State,
    /// Who looked the last time. Nobody while it was not looked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) looked: Option<Looked>,
}

/// What a record is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Shows {
    /// That a mail is signed for the domain (DKIM).
    Signature,
    /// Which servers may write for the domain (SPF).
    MaySend,
    /// Where a mail that cannot be delivered goes back to.
    ReturnPath,
    /// What receivers do with a mail that shows neither (DMARC).
    Policy,
}

/// The kind of a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub(crate) enum Kind {
    /// A text.
    Txt,
    /// Another name.
    Cname,
    /// Where mail for the domain goes.
    Mx,
}

/// What was found of a record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "is")]
pub(crate) enum State {
    /// It is there with its value.
    Found,
    /// It is not there.
    Missing,
    /// It is there with another value.
    Different {
        /// The value that is there, when whoever looked says it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
    },
    /// Nobody could look.
    NotChecked {
        /// Why, one sentence a person reads.
        because: String,
    },
}

/// Who looked for a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Looked {
    /// The mail service.
    Service,
    /// This server.
    Ourselves,
}

impl Shows {
    /// What a record a mail service asks for is for. The service does not say it, but each of the four has its form.
    fn of(record: &DnsRecord) -> Self {
        let name = record.name.to_ascii_lowercase();
        let value = record.value.trim().to_ascii_lowercase();
        if name.contains("._domainkey") {
            Self::Signature
        } else if name.starts_with("_dmarc") {
            Self::Policy
        } else if value.starts_with("v=spf1") {
            Self::MaySend
        } else {
            Self::ReturnPath
        }
    }
}

/// A record as the mail service answered it, which is also who looked.
impl From<DnsRecord> for Record {
    fn from(record: DnsRecord) -> Self {
        Self {
            shows: Shows::of(&record),
            kind: match record.kind {
                RecordKind::Txt => Kind::Txt,
                RecordKind::Cname => Kind::Cname,
                RecordKind::Mx => Kind::Mx,
            },
            name: record.name,
            wanted: record.value,
            state: match record.found {
                RecordFound::Found => State::Found,
                RecordFound::Missing => State::Missing,
                RecordFound::OtherValue { value } => State::Different { value },
            },
            looked: Some(Looked::Service),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn asked(kind: RecordKind, name: &str, value: &str) -> Record {
        Record::from(DnsRecord {
            kind,
            name: name.to_owned(),
            value: value.to_owned(),
            found: RecordFound::Missing,
        })
    }

    #[test]
    fn each_record_a_service_asks_for_says_what_it_is_for() {
        use RecordKind::{Cname, Mx, Txt};
        let records = [
            (
                Txt,
                "s1._domainkey.example.com",
                "v=DKIM1; p=abc",
                Shows::Signature,
            ),
            (
                Cname,
                "S2._DomainKey.example.com",
                "s2.mail.test",
                Shows::Signature,
            ),
            (
                Txt,
                "send.example.com",
                "v=spf1 include:mail.test ~all",
                Shows::MaySend,
            ),
            (Txt, "_dmarc.example.com", "v=DMARC1; p=none", Shows::Policy),
            (
                Mx,
                "send.example.com",
                "10 back.mail.test",
                Shows::ReturnPath,
            ),
            (
                Cname,
                "bounces.example.com",
                "back.mail.test",
                Shows::ReturnPath,
            ),
        ];
        for (kind, name, value, shows) in records {
            let record = asked(kind, name, value);
            assert_eq!(record.shows, shows, "{name}");
            assert_eq!(record.looked, Some(Looked::Service));
        }
    }

    #[test]
    fn a_record_nobody_could_look_for_says_why() {
        let mut record = asked(RecordKind::Txt, "example.com", "v=spf1 -all");
        record.state = State::NotChecked {
            because: "The name server of example.com did not answer.".to_owned(),
        };
        record.looked = None;
        let kept = json!({
            "shows": "may-send",
            "kind": "TXT",
            "name": "example.com",
            "wanted": "v=spf1 -all",
            "state": {
                "is": "not-checked",
                "because": "The name server of example.com did not answer.",
            },
        });
        assert_eq!(serde_json::to_value(&record).expect("a row"), kept);
        let back: Record = serde_json::from_value(kept).expect("a record");
        assert_eq!(back, record);
    }
}
