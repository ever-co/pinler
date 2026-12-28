// SPDX-License-Identifier: Apache-2.0
//! What Pinler looks at in a pitch before a person approves it. A check that blocks holds the approval; a warning is
//! shown and left to the person.

use ever_pinler_text_rules::address::is_role_email;
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::limits::pitch::LONG_WORDS;
use ever_pinler_text_rules::passages::quoted_passages;
use ever_pinler_text_rules::words::words;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::figures::unsupported_figure;
use super::kinds::ConsentRegion;
use super::links::linked_sites;
use super::message::{Draft, Sender};
use super::offers::payment_offer;

/// How much a check weighs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = PitchCheckSeverity)]
pub(crate) enum Severity {
    /// It holds the approval.
    Blocking,
    /// The person decides.
    Warning,
}

/// What a check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = PitchCheckCode)]
pub(crate) enum CheckCode {
    MissingSubject,
    MissingBody,
    PaymentOffer,
    PageUnread,
    QuoteNotOnPage,
    NoOwnLink,
    OtherSiteLink,
    MissingSender,
    MissingPostalAddress,
    MissingOptOut,
    NoRecipient,
    ConsentRegion,
    UnsupportedFigure,
    LongPitch,
}

/// One finding, with its sentence for the person. The table keeps the findings of the last check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = PitchCheck)]
pub(crate) struct Check {
    pub(crate) code: CheckCode,
    pub(crate) severity: Severity,
    pub(crate) message: String,
}

impl Check {
    fn blocking(code: CheckCode, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Blocking,
            message: message.into(),
        }
    }

    fn warning(code: CheckCode, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Warning,
            message: message.into(),
        }
    }
}

/// What a pitch is checked against.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Deserialize), serde(rename_all = "camelCase"))]
pub(crate) struct Context {
    /// The project's own sites, the domain and the website of the product.
    pub(crate) own_hosts: Vec<String>,
    /// The site of the page the pitch is about.
    pub(crate) prospect_host: String,
    /// The page as it was read when the pitch was prepared, or nothing when it could not be read. For an answer, also
    /// the replies it answers.
    pub(crate) page_text: Option<String>,
    /// All the product profile says, so a figure can be traced to it.
    pub(crate) profile_text: String,
    pub(crate) sender: Option<Sender>,
    pub(crate) consent_region: Option<ConsentRegion>,
}

/// The findings of a pitch: those that block first, each group in the order they are looked for.
///
/// `needs_own_link` says that the pitch must link one of the project's own sites, as the first message of a thread
/// does.
pub(crate) fn pitch_checks(draft: &Draft, context: &Context, needs_own_link: bool) -> Vec<Check> {
    let mut found = Vec::new();
    found.extend(empty_parts(draft));
    found.extend(offer_of_money(&draft.body));
    found.extend(quotes(&draft.body, context.page_text.as_deref()));
    found.extend(links(draft, context, needs_own_link));
    found.extend(footer(&draft.footer, context.sender.as_ref()));
    found.extend(recipient(draft.recipient(), context.consent_region));
    found.extend(figures(&draft.body, context));
    found.extend(length(&draft.body));
    let (blocking, warnings): (Vec<Check>, Vec<Check>) = found
        .into_iter()
        .partition(|check| check.severity == Severity::Blocking);
    [blocking, warnings].concat()
}

/// The findings that hold the approval.
pub(crate) fn blocking(checks: &[Check]) -> Vec<&Check> {
    let held = checks
        .iter()
        .filter(|check| check.severity == Severity::Blocking);
    held.collect()
}

fn empty_parts(draft: &Draft) -> Vec<Check> {
    let mut found = Vec::new();
    if trim(&draft.subject).is_empty() {
        found.push(Check::blocking(
            CheckCode::MissingSubject,
            "Write a subject line.",
        ));
    }
    if trim(&draft.body).is_empty() {
        found.push(Check::blocking(CheckCode::MissingBody, "Write the pitch."));
    }
    found
}

fn offer_of_money(body: &str) -> Option<Check> {
    let offer = payment_offer(body)?;
    let message =
        format!("The pitch offers payment (\"{offer}\"). A mention request offers no money.");
    Some(Check::blocking(CheckCode::PaymentOffer, message))
}

const PAGE_UNREAD: &str = "Pinler could not read the page, so it cannot check the quotes. Prepare the pitch again to read the page once more, or take the quotes out.";

fn quotes(body: &str, page: Option<&str>) -> Vec<Check> {
    let passages = quoted_passages(body);
    if passages.is_empty() {
        return Vec::new();
    }
    let Some(page) = page else {
        return vec![Check::blocking(CheckCode::PageUnread, PAGE_UNREAD)];
    };
    let page = format!(" {} ", words(page));
    let missing = passages
        .into_iter()
        .filter(|passage| !page.contains(&format!(" {} ", words(passage))));
    let not_there = missing.map(|passage| {
        let message = format!(
            "This quote is not on the page: \"{passage}\". Quote the page word for word or rephrase it."
        );
        Check::blocking(CheckCode::QuoteNotOnPage, message)
    });
    not_there.collect()
}

fn links(draft: &Draft, context: &Context, needs_own_link: bool) -> Vec<Check> {
    let linked = linked_sites(&draft.body, &context.own_hosts, &context.prospect_host);
    let mut found = Vec::new();
    if needs_own_link && !linked.own {
        let message = format!(
            "The pitch links none of your pages. Add the page you propose: {}",
            draft.target_url
        );
        found.push(Check::blocking(CheckCode::NoOwnLink, message));
    }
    if let Some(elsewhere) = linked.elsewhere {
        let message =
            format!("The pitch links {elsewhere}, which is neither your site nor theirs.");
        found.push(Check::warning(CheckCode::OtherSiteLink, message));
    }
    found
}

const NO_SENDER: &str = "Say who the pitch is from under Sender before approving it.";
const NO_FOOTER: &str =
    "This pitch has no footer yet. Save the sender again under Sender to add it, then approve.";
const NO_POSTAL_ADDRESS: &str = "The footer has no postal address. Some laws on commercial e-mail, such as in the United States, ask for one. Add it under Sender.";
const NO_OPT_OUT: &str =
    "The footer does not say how to stop hearing from you. Add an opt-out line under Sender.";

/// A pitch prepared while the sender was being saved can lack the footer although a sender is saved now.
fn footer(footer: &str, sender: Option<&Sender>) -> Vec<Check> {
    let Some(sender) = sender.filter(|sender| !trim(&sender.name).is_empty()) else {
        return vec![Check::blocking(CheckCode::MissingSender, NO_SENDER)];
    };
    if trim(footer).is_empty() {
        return vec![Check::blocking(CheckCode::MissingSender, NO_FOOTER)];
    }
    let mut found = Vec::new();
    if is_blank(sender.postal_address.as_deref()) {
        found.push(Check::warning(
            CheckCode::MissingPostalAddress,
            NO_POSTAL_ADDRESS,
        ));
    }
    if is_blank(sender.opt_out.as_deref()) {
        found.push(Check::warning(CheckCode::MissingOptOut, NO_OPT_OUT));
    }
    found
}

fn is_blank(text: Option<&str>) -> bool {
    text.is_none_or(|text| trim(text).is_empty())
}

const NO_RECIPIENT: &str =
    "No address to send to. Copy the pitch and use the site's contact page or form.";
const UK_CONSENT: &str = "This looks like one person's address on a UK site. UK rules can ask for their consent first when they work for themselves.";
const CANADIAN_CONSENT: &str = "This looks like one person's address on a Canadian site. Canada's anti-spam law allows it only when the address is published without a no-e-mail note and the pitch is about their work.";

fn recipient(to: Option<&str>, region: Option<ConsentRegion>) -> Option<Check> {
    let Some(to) = to else {
        return Some(Check::warning(CheckCode::NoRecipient, NO_RECIPIENT));
    };
    if is_role_email(to) {
        return None;
    }
    let message = match region? {
        ConsentRegion::Uk => UK_CONSENT,
        ConsentRegion::Ca => CANADIAN_CONSENT,
    };
    Some(Check::warning(CheckCode::ConsentRegion, message))
}

fn figures(body: &str, context: &Context) -> Option<Check> {
    let page = context.page_text.as_deref().unwrap_or_default();
    let known = format!("{}\n{page}", context.profile_text);
    let figure = unsupported_figure(body, &known)?;
    let message = format!(
        "The pitch says \"{figure}\", which neither your product profile nor the page says. Add it to the profile or take it out."
    );
    Some(Check::warning(CheckCode::UnsupportedFigure, message))
}

fn length(body: &str) -> Option<Check> {
    let words = words(body);
    let count = words.split(' ').filter(|word| !word.is_empty()).count();
    let message = format!("The pitch has {count} words. Keep it under {LONG_WORDS}.");
    (count > LONG_WORDS).then(|| Check::warning(CheckCode::LongPitch, message))
}
