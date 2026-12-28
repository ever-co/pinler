// SPDX-License-Identifier: Apache-2.0
//! Senders, and the service `delivery.senders@1`.

use ever_pinler_approvals_api::{Fingerprint, PurposeKind};
use ever_pinler_connections_api::AccountId;
use ever_pinler_core::contract;
use ever_pinler_core::problem::{MissingSetup, Problem};
use ever_pinler_inbox_api::SenderId;
use ever_pinler_mail_api::Address;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;

use crate::good_hours::{AskGoodHours, GoodHours};

/// The most days [`DeliverySenders::coming`] looks ahead.
pub const MAX_DAYS_AHEAD: u16 = 366;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// Everything a reader sees of a sender.
///
/// Its **mark** is the fingerprint of exactly this, made with the library `approval-mark`. A yes names the mark, so it ends
/// as soon as one of these changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SenderFace {
    /// The name people read.
    pub name: String,
    /// The address it writes from.
    pub address: Address,
    /// Where answers go, when that is another address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<Address>,
    /// The company that writes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
    /// Its postal address. Marketing needs one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub postal_address: Option<String>,
    /// Its page about privacy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy_page: Option<String>,
}

/// How far a sender is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SenderState {
    /// Something is missing, such as the proof of its domain. It writes to members of the workspace only.
    Testing,
    /// Everything is there.
    Open,
    /// It is paused. What it cannot send waits.
    Paused,
}

/// Why a sender is paused.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum PauseReason {
    /// Somebody paused it.
    ByHand,
    /// Too many addresses take no mail.
    Bounces,
    /// Too many people marked its mail as spam.
    Complaints,
    /// A record of its domain is missing.
    Domain,
    /// The mail service refused the sign-in.
    Login,
}

impl PauseReason {
    /// Whether it stops this too. A pause by hand, a refused sign-in and a missing record of the domain stop everything. The
    /// others keep service mail and answers going, because somebody waits for them.
    #[must_use]
    pub const fn stops(self, purpose: PurposeKind) -> bool {
        match self {
            Self::ByHand | Self::Login | Self::Domain => true,
            Self::Bounces | Self::Complaints => {
                matches!(purpose, PurposeKind::Marketing | PurposeKind::Outreach)
            }
        }
    }
}

/// What comes to be known of the mails of a sender after they went out. What it does not measure is unknown and never zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Measures {
    /// Whether its mail service says which mails arrived and which came back.
    pub reports: bool,
    /// Whether the clicks on links are counted.
    pub clicks: bool,
}

/// A sender of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Sender {
    /// The sender.
    pub id: SenderId,
    /// What people see of it.
    pub face: SenderFace,
    /// The mark of that.
    pub mark: Fingerprint,
    /// The connection to the mail service that carries its mail. Nothing while there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<AccountId>,
    /// How far it is.
    pub state: SenderState,
    /// Whether the project writes from it when nobody chose one.
    pub is_default: bool,
    /// Its time zone, by a name of the IANA list such as `Europe/Lisbon`. Its days, its hours and its pace are counted in it.
    pub time_zone: String,
    /// What it measures.
    pub measures: Measures,
}

/// The senders of a project that are wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListSenders {
    /// The project.
    pub project: ProjectId,
}

/// Somebody would like to know whether a sender can send.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskReady {
    /// The project.
    pub project: ProjectId,
    /// The sender.
    pub sender: SenderId,
    /// What for.
    pub purpose: PurposeKind,
}

/// One thing a sender lacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Lacking {
    /// What a person reads, one sentence.
    pub sentence: String,
    /// The stable word for it, the page where it is added, and what works without it.
    pub setup: MissingSetup,
}

/// Whether a sender can send this now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Readiness {
    /// How far it is.
    pub state: SenderState,
    /// What it lacks for this. It is ready when nothing is here.
    pub lacks: Vec<Lacking>,
    /// How many of this kind it sent today, in its own time zone.
    pub sent_today: u32,
    /// How many of this kind it may send today. For letters at most the ceiling of [`letter_pace`](crate::letter_pace).
    pub most_a_day: u32,
}

impl Readiness {
    /// Whether it can send. Its day may still be full.
    #[must_use]
    pub const fn is_ready(&self) -> bool {
        self.lacks.is_empty()
    }
}

/// Asks how many mails a sender may still send on each of the next days.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskComing {
    /// The project.
    pub project: ProjectId,
    /// The sender.
    pub sender: SenderId,
    /// What for.
    pub purpose: PurposeKind,
    /// How many days, today among them. Fewer than 1 is 1, and more than [`MAX_DAYS_AHEAD`] are as many as that.
    pub days: u16,
}

/// One of the next days of a sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ComingDay {
    /// The day, in the time zone of the sender.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub on: Date,
    /// How many of this kind it may still send on it, beside what went already and what waits.
    pub places: u32,
}

contract! {
    /// Who a project writes from.
    pub trait DeliverySenders = "delivery.senders" @ 1, Service {
        /// The senders of a project, the default first and then by name. None that was deleted.
        fn list(ListSenders) -> Vec<Sender> as "list", resend Safe;
        /// Whether one of them can send this now, and what it lacks.
        fn ready(AskReady) -> Result<Readiness, Problem> as "ready", resend Safe;
        /// What one of them may still send on each of the next days, today first and no day left out, for the day on which the
        /// last mail of many goes. It counts with the pace of today and with a warm-up that goes on without a pause, so
        /// whoever shows a day from it says "about". Empty while the sender cannot send this, and `ready` says why.
        fn coming(AskComing) -> Result<Vec<ComingDay>, Problem> as "coming", resend Safe;
        /// In which two hours of the week the people of one of them react most.
        fn good_hours(AskGoodHours) -> Result<GoodHours, Problem> as "good-hours", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ever_pinler_core::contract::{Contract, Resend};
    use serde_json::Value;

    use super::*;

    fn face() -> SenderFace {
        let text = |text: &str| Some(text.to_owned());
        SenderFace {
            name: "Ada at Acme".to_owned(),
            address: Address::parse("news@acme.example.com").expect("an address"),
            reply_to: None,
            company: text("Acme Example Ltd"),
            postal_address: text("1 Harbour Way, Exampletown"),
            privacy_page: text("https://acme.example.com/privacy"),
        }
    }

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn DeliverySenders as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("list", Resend::Safe, false),
            ("ready", Resend::Safe, false),
            ("coming", Resend::Safe, false),
            ("good-hours", Resend::Safe, false),
        ];
        assert_eq!(marks, expected);
        let name = <dyn DeliverySenders as Contract>::CONTRACT.to_string();
        assert_eq!(name, "delivery.senders@1");
    }

    #[test]
    fn a_coming_day_is_written_as_a_day() {
        let day = Date::from_calendar_date(2026, time::Month::March, 2).expect("a day");
        let coming = ComingDay {
            on: day,
            places: 50,
        };
        let written = serde_json::json!({ "on": "2026-03-02", "places": 50 });
        assert_eq!(serde_json::to_value(coming).expect("JSON"), written);
        let read: ComingDay = serde_json::from_value(written).expect("the same");
        assert_eq!(read, coming);
    }

    #[test]
    fn each_thing_a_reader_sees_changes_the_written_form() {
        let other = |text: &str| Some(format!("another {text}"));
        let address = || Address::parse("team@acme.example.com").expect("an address");
        let faces = [
            face(),
            SenderFace {
                name: "Tom at Acme".to_owned(),
                ..face()
            },
            SenderFace {
                address: address(),
                ..face()
            },
            SenderFace {
                reply_to: Some(address()),
                ..face()
            },
            SenderFace {
                company: other("company"),
                ..face()
            },
            SenderFace {
                postal_address: other("street"),
                ..face()
            },
            SenderFace {
                privacy_page: other("page"),
                ..face()
            },
        ];
        let written: BTreeSet<String> = faces
            .iter()
            .map(|one| serde_json::to_string(one).expect("JSON"))
            .collect();
        assert_eq!(written.len(), faces.len());
        let members = serde_json::to_value(&faces[3]).expect("JSON");
        assert_eq!(members.as_object().map(serde_json::Map::len), Some(6));
        assert_ne!(members["reply_to"], Value::Null);
    }

    #[test]
    fn a_pause_for_its_figures_keeps_what_somebody_waits_for() {
        let kinds = [
            PurposeKind::Service,
            PurposeKind::Marketing,
            PurposeKind::Outreach,
            PurposeKind::Reply,
        ];
        for reason in [PauseReason::Bounces, PauseReason::Complaints] {
            let stops = kinds.map(|kind| reason.stops(kind));
            assert_eq!(stops, [false, true, true, false], "{reason:?}");
        }
        for reason in [PauseReason::ByHand, PauseReason::Domain, PauseReason::Login] {
            assert_eq!(kinds.map(|kind| reason.stops(kind)), [true; 4]);
        }
    }
}
