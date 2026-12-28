// SPDX-License-Identifier: Apache-2.0
//! What the made-up service writes into a request, and how it is read.

use ever_pinler_core::contract::Answer;
use ever_pinler_mailbox_api::IncomingMail;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;

use crate::failure::callback_refused;
use crate::{About, CallbackRead, CallbackReply, Report, ReportId, ReportKind, SendKey, ServiceId};

/// What the service tells about one mail, in its own words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToldReport {
    /// The id of what it tells.
    pub id: String,
    /// The word of the service: the name of a [`ReportKind`], or another one such as `opened`.
    pub what: String,
    /// The mail at the service.
    pub mail: String,
    /// Our key, when the service knows it.
    #[serde(default)]
    pub key: Option<String>,
    /// The number of a reason.
    #[serde(default)]
    pub code: Option<String>,
    /// Whether it gave up.
    #[serde(default)]
    pub gave_up: bool,
    /// When it happened.
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
}

/// One thing in a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// Something that happened to a mail.
    Report(ToldReport),
    /// A mail somebody wrote.
    Mail(Box<IncomingMail>),
}

#[derive(Deserialize)]
struct Body {
    told: Vec<ToldReport>,
    mails: Vec<IncomingMail>,
}

/// The body the service sends for these.
pub(super) fn body(told: &[Told]) -> Vec<u8> {
    let mut reports = Vec::new();
    let mut mails = Vec::new();
    for one in told {
        match one {
            Told::Report(report) => reports.push(json!(report)),
            Told::Mail(mail) => mails.push(json!(mail)),
        }
    }
    json!({ "told": reports, "mails": mails })
        .to_string()
        .into_bytes()
}

/// The word of the made-up service for an open.
const OPENED: &str = "opened";

/// Reads a proven body. What the service tells in a word that is not known is left out and counted, but for an open.
pub(super) fn read(body: &[u8], takes_mail_in: bool) -> Answer<CallbackRead> {
    let body: Body = serde_json::from_slice(body).map_err(|_| callback_refused("body"))?;
    let mut reports = Vec::new();
    let mut left_out = 0;
    for told in body.told {
        match serde_json::from_value(Value::String(told.what.clone())) {
            Ok(kind) => reports.push(report(kind, told)?),
            Err(_) if told.what == OPENED => {}
            Err(_) => left_out += 1,
        }
    }
    let mails = if takes_mail_in {
        body.mails
    } else {
        Vec::new()
    };
    Ok(CallbackRead {
        reports,
        left_out,
        mails,
        counts_once: None,
        reply: CallbackReply::default(),
    })
}

fn report(kind: ReportKind, told: ToldReport) -> Answer<Report> {
    let refused = || callback_refused("body");
    let about = match told.key {
        Some(key) => About::Key(SendKey::parse(key).map_err(|_| refused())?),
        None => About::ServiceId(ServiceId::new(told.mail).map_err(|_| refused())?),
    };
    Ok(Report {
        id: ReportId::new(told.id).map_err(|_| refused())?,
        about,
        kind,
        is_final: kind != ReportKind::BouncedForNow || told.gave_up,
        code: told.code,
        at: told.at,
    })
}
