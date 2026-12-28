// SPDX-License-Identifier: Apache-2.0
//! Offers of money for a mention, which no pitch may make.
//!
//! Paying for a link, a mention or a place, an amount offered, or a sponsored post is an offer. The words of a product,
//! such as "does not charge a fee per booking" or "compensation reports", offer nothing.

use std::sync::LazyLock;

use ever_pinler_text_rules::characters::is_space;
use regex::Regex;

use crate::domain::text::pattern;

/// "We would be happy to pay", unless attention or tribute follows. It comes first where both patterns begin at the
/// same place.
static WILLING: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let will = r"(?:'ll|'d|'re|'m|\s+will|\s+would|\s+can|\s+could|\s+are|\s+am)";
    let gladly = r"(?:\s+(?:be\s+)?(?:happy|willing|glad|able)\s+to)?";
    pattern(&format!(r"\b(?:we|i){will}{gladly}\s+(?:pay|compensate)\b"))
});

static OFFER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let place = concat!(
        r"(?:(?:a|an|the|your|this|that|each|every|one)\s+)?",
        r"(?:(?:back)?links?|mentions?|placements?|inclusion|(?:guest|sponsored)\s+posts?)\b"
    );
    let amount =
        r"(?:[$€£¥]\s?\d|\b\d[\d,.]*\s?(?:[$€£¥]|(?:usd|eur|gbp|dollars?|euros?|pounds?)\b))";
    let money = "(?:fee|payment|compensation|commission|money)";
    let sponsored =
        "(?:posts?|links?|content|articles?|placements?|mentions?|reviews?|newsletters?|episodes?)";
    let offers = [
        r"\b(?:can|could|may|shall)\s+(?:we|i)\s+(?:pay|compensate)\b".to_owned(),
        r"\bpay\s+you\s+to\b".to_owned(),
        format!(r"\bpa(?:y|id|ying)\s+(?:\S+\s+){{0,3}}?for\s+{place}"),
        format!(r"\boffer(?:ing)?\s+(?:you\s+)?{amount}"),
        format!(r"\boffer(?:ing)?\s+(?:you\s+)?(?:(?:a|an|some)\s+)?{money}\b"),
        format!(
            r"\b{money}\s+(?:\S+\s+){{0,2}}?(?:for|in\s+exchange\s+for|in\s+return\s+for)\s+{place}"
        ),
        r"\bpaid\s+(?:(?:back)?links?|mentions?|placements?|posts?|articles?)\b".to_owned(),
        r"\bsponsorship\b".to_owned(),
        format!(r"\bsponsor(?:ed|ing)?\s+(?:(?:a|an|the|your|this)\s+)?{sponsored}\b"),
        r"\bin\s+exchange\s+for\s+(?:a\s+)?(?:payment|money|fee)\b".to_owned(),
    ];
    pattern(&offers.join("|"))
});

/// The first words of a text that offer money for the mention, with plain apostrophes.
pub(crate) fn payment_offer(text: &str) -> Option<String> {
    let plain = text.replace(['‘', '’', 'ʼ'], "'");
    let lower = plain.to_ascii_lowercase();
    let willing = WILLING
        .as_ref()
        .and_then(|pattern| willing_offer(pattern, &lower));
    let other = OFFER
        .as_ref()
        .and_then(|pattern| pattern.find(&lower))
        .map(|found| found.range());
    let first = match (willing, other) {
        (Some(willing), Some(other)) if other.start < willing.start => other,
        (Some(willing), _) => willing,
        (None, other) => other?,
    };
    Some(plain[first].to_owned())
}

fn willing_offer(pattern: &Regex, lower: &str) -> Option<std::ops::Range<usize>> {
    let mut offers = pattern.find_iter(lower).map(|found| found.range());
    offers.find(|offer| !gives_no_money(&lower[offer.end..]))
}

/// "Pay attention" and "pay tribute".
fn gives_no_money(after: &str) -> bool {
    let next = after.trim_start_matches(is_space);
    let is_apart = next.len() < after.len();
    is_apart && (next.starts_with("attention") || next.starts_with("tribute"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_offer_is_named_as_it_is_written() {
        let offer = |text| payment_offer(text);
        assert_eq!(
            offer("We’ll pay attention, and we WOULD pay.").as_deref(),
            Some("we WOULD pay")
        );
        assert_eq!(
            offer("Paid links are fine and we can pay.").as_deref(),
            Some("Paid links")
        );
        assert_eq!(
            offer("I would pay tribute to paid posts.").as_deref(),
            Some("paid posts")
        );
        assert_eq!(offer("We will pay\u{feff}attention."), None);
        assert_eq!(offer(""), None);
    }
}
