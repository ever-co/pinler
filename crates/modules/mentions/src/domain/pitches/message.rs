// SPDX-License-Identifier: Apache-2.0
//! What an approval covers, and the message a person sends from it.

use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::limits::pitch as limits;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;

/// What a browser leaves as it is in a part of an address.
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// The same for the recipient of a mail address, which keeps its `@`. A `?`, `&`, `#`, `%` or `,` in it would else
/// read as a header or as a second recipient (RFC 6068).
const RECIPIENT: &AsciiSet = &COMPONENT.remove(b'@');

/// Who a pitch is from, as the footer says it. The settings of a project keep it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OutreachSender)]
pub(crate) struct Sender {
    pub(crate) name: String,
    #[schema(required = true)]
    pub(crate) company: Option<String>,
    #[schema(required = true)]
    pub(crate) postal_address: Option<String>,
    #[schema(required = true)]
    pub(crate) opt_out: Option<String>,
}

/// Whether an approval covers what a pitch says now. Each change of its parts makes another hash.
pub(crate) fn is_approved(approved_hash: Option<&str>, content_hash: &str) -> bool {
    approved_hash == Some(content_hash)
}

/// What an approval covers: the recipient, the message, its footer and the page it proposes.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Serialize, Deserialize), serde(rename_all = "camelCase"))]
pub(crate) struct Draft {
    pub(crate) to: Option<String>,
    pub(crate) subject: String,
    pub(crate) body: String,
    pub(crate) footer: String,
    pub(crate) target_url: String,
}

impl Draft {
    /// The address to send to, when there is one.
    pub(crate) fn recipient(&self) -> Option<&str> {
        self.to.as_deref().filter(|address| !address.is_empty())
    }

    /// The text of the message: what was written, and the footer under it.
    pub(crate) fn text(&self) -> String {
        let body = trim(&self.body);
        if self.footer.is_empty() {
            return body.to_owned();
        }
        format!("{body}\n\n{}", self.footer)
    }

    /// What an approval names. Another recipient, text, footer or page gives another one, and needs a new approval.
    pub(crate) fn content_hash(&self) -> String {
        let fields = json!([
            self.to,
            self.subject,
            self.body,
            self.footer,
            self.target_url
        ]);
        ever_pinler_stable_json::sha256(&fields)
    }

    /// What the person sends, and the address that opens their mail app with it.
    pub(crate) fn handoff(&self) -> Handoff {
        let text = self.text();
        let mailto = self
            .recipient()
            .map(|to| mail_address(to, &self.subject, &text));
        Handoff {
            to: self.to.clone(),
            subject: self.subject.clone(),
            text,
            mailto: mailto.filter(|address| address.len() <= limits::MAILTO),
        }
    }
}

/// The approved message, ready to send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Handoff {
    pub(crate) to: Option<String>,
    pub(crate) subject: String,
    pub(crate) text: String,
    /// The address that opens the mail app with the message filled in, unless it is too long for one.
    pub(crate) mailto: Option<String>,
}

fn mail_address(to: &str, subject: &str, text: &str) -> String {
    let to = utf8_percent_encode(to, RECIPIENT);
    let subject = utf8_percent_encode(subject, COMPONENT);
    let text = utf8_percent_encode(text, COMPONENT);
    format!("mailto:{to}?subject={subject}&body={text}")
}

/// The footer of a message: the name with the company, the postal address, and how to hear no more.
pub(crate) fn footer_text(sender: Option<&Sender>) -> String {
    let Some(sender) = sender else {
        return String::new();
    };
    let company = sender.company.as_deref().filter(|name| !name.is_empty());
    let signature = match company {
        Some(company) => format!("{}, {company}", sender.name),
        None => sender.name.clone(),
    };
    let lines = [
        Some(signature.as_str()),
        sender.postal_address.as_deref(),
        sender.opt_out.as_deref(),
    ];
    let filled = lines
        .into_iter()
        .flatten()
        .filter(|line| !trim(line).is_empty());
    filled.collect::<Vec<&str>>().join("\n")
}
