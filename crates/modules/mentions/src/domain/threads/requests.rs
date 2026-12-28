// SPDX-License-Identifier: Apache-2.0
//! What a reply asks for. The rules are fixed, so the same reply always reads the same way.

use std::sync::LazyLock;

use ever_pinler_text_rules::characters::trim;
use regex::Regex;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::kinds::{RequestKind, ThreadState};
use crate::domain::text::{first_match, pattern};

/// Something a reply asks for that only the person can decide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = OutreachReplyRequest)]
pub(crate) struct ReplyRequest {
    pub(crate) kind: RequestKind,
    /// The words of the reply that matched.
    pub(crate) found: String,
    /// The sentence for the person.
    pub(crate) message: String,
}

struct Rule {
    kind: RequestKind,
    /// The words of the first pattern that fits are shown.
    patterns: Vec<Regex>,
    message: &'static str,
}

const AMOUNT: &str =
    r"[$€£¥]\s?\d+(?:[.,]\d+)?|\b\d+(?:[.,]\d+)?\s?(?:usd|eur|euros?|dollars?|gbp|pounds?)\b";
const PRICE: &str = r"\b(?:fees?|prices?|pricing|rate card|(?:our|my|the) rates?|invoice|paypal|payment|charges?)\b";
const PAID_PLACEMENT: &str = r"\b(?:sponsor(?:ed|ship)?|paid (?:posts?|placements?|links?|mentions?|articles?|listings?|reviews?)|advertorials?|advertis(?:e|ing|ement))\b";
const LINK_EXCHANGE: &str = r"\b(?:link exchanges?|exchange links|swap links|link swaps?|links? back|backlinks? to (?:us|our)|link to (?:us|our (?:site|page|blog))|reciprocal(?: links?)?)\b";
const GUEST_POST: &str = r"\b(?:guest (?:posts?|articles?|blogs?|blogging|contributions?)|write for us|contributor posts?)\b";

/// An amount says more about what is asked than a word such as "fee", so it is looked for first.
static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let rule = |kind, patterns: &[&str], message| Rule {
        kind,
        patterns: patterns
            .iter()
            .filter_map(|source| pattern(source))
            .collect(),
        message,
    };
    vec![
        rule(
            RequestKind::Price,
            &[AMOUNT, PRICE],
            "It names a price or a fee",
        ),
        rule(
            RequestKind::PaidPlacement,
            &[PAID_PLACEMENT],
            "It offers a sponsored or paid placement",
        ),
        rule(
            RequestKind::LinkExchange,
            &[LINK_EXCHANGE],
            "It asks for a link back or a link exchange",
        ),
        rule(
            RequestKind::GuestPost,
            &[GUEST_POST],
            "It offers a guest post",
        ),
    ]
});

/// What a reply asks for, each kind once. An ordinary reply asks for nothing.
pub(crate) fn reply_requests(text: &str) -> Vec<ReplyRequest> {
    let requests = RULES.iter().filter_map(|rule| {
        let mut words = rule
            .patterns
            .iter()
            .filter_map(|one| first_match(Some(one), text));
        let words = trim(words.next()?);
        Some(ReplyRequest {
            kind: rule.kind,
            found: words.to_owned(),
            message: format!("{} (\"{words}\").", rule.message),
        })
    });
    requests.collect()
}

/// Where a thread stands after a reply. One that asks for any of these waits for the person: Pinler and agents write
/// nothing for it.
pub(crate) fn state_after_reply(requests: &[ReplyRequest]) -> ThreadState {
    if requests.is_empty() {
        return ThreadState::Replied;
    }
    ThreadState::NeedsYou
}
