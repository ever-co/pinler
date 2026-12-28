// SPDX-License-Identifier: Apache-2.0
//! Headlines a person or an agent adds, each checked on its own: a wrong one is skipped with its reason and the others
//! go on.

use ever_pinler_text_rules::characters::is_space;
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::length::utf16_units;
use ever_pinler_text_rules::limits::content::{BRIEF, HEADLINE};
use ever_pinler_text_rules::words::{slug, text_key};
use serde_json::{Map, Value};

use crate::gate::{Gate, NO_WORDS, Refusal, Rule, is_slug};
use crate::suggestions::Evidence;
use crate::tables::kinds::{HeadlineOrigin, HeadlineState};

/// The members an added headline may have.
const MEMBERS: [&str; 4] = ["headline", "slug", "brief", "keyword"];
/// The longest search query that is kept. A longer one is cut.
const KEYWORD: usize = 200;

/// A headline that passed the gate.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NewHeadline {
    pub(crate) headline: String,
    pub(crate) slug: String,
    pub(crate) brief: Option<String>,
    pub(crate) keyword: Option<String>,
    pub(crate) origin: HeadlineOrigin,
    pub(crate) state: HeadlineState,
    /// The research a suggestion comes from.
    pub(crate) evidence: Option<Evidence>,
}

/// A headline that does not join the plan, with its text as far as it had one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Skipped {
    pub(crate) headline: Option<String>,
    pub(crate) refusal: Refusal,
}

/// Checks a headline as it was sent, member by member and against the plan. The gate then counts it.
pub(crate) fn added(item: &Map<String, Value>, gate: &mut Gate) -> Result<NewHeadline, Skipped> {
    let skip = |headline: Option<&str>, rule: Rule, reason: &str| Skipped {
        headline: headline.map(str::to_owned),
        refusal: Refusal::new(rule, reason),
    };
    let known = |name: &&String| MEMBERS.contains(&name.as_str());
    if let Some(unknown) = item.keys().find(|name| !known(name)) {
        let reason = format!("Unknown field {unknown}.");
        return Err(skip(None, Rule::InvalidItem, &reason));
    }
    let Some(Value::String(written)) = item.get("headline") else {
        let reason = "Give each item a headline.";
        return Err(skip(None, Rule::EmptyHeadline, reason));
    };
    let headline = single_spaced(written);
    if text_key(&headline).is_empty() {
        let shown = Some(headline.as_str()).filter(|text| !text.is_empty());
        return Err(skip(shown, Rule::EmptyHeadline, NO_WORDS));
    }
    let skip = |rule: Rule, reason: &str| skip(Some(&headline), rule, reason);
    if utf16_units(&headline) > HEADLINE {
        let reason = format!("Keep the headline within {HEADLINE} characters.");
        return Err(skip(Rule::HeadlineTooLong, &reason));
    }
    let texts = [item.get("brief"), item.get("keyword")].map(optional_text);
    let [Ok(brief), Ok(keyword)] = texts else {
        let reason = "Brief and keyword are text.";
        return Err(skip(Rule::InvalidItem, reason));
    };
    if brief
        .as_deref()
        .is_some_and(|text| utf16_units(text) > BRIEF)
    {
        let reason = format!("Keep the brief within {BRIEF} characters.");
        return Err(skip(Rule::BriefTooLong, &reason));
    }
    let slug = match item.get("slug") {
        None => slug(&headline),
        Some(sent) => sent.as_str().unwrap_or_default().to_owned(),
    };
    if !is_slug(&slug) {
        let reason = "Give a slug of lowercase letters, digits and single hyphens.";
        return Err(skip(Rule::InvalidSlug, reason));
    }
    if let Some(refusal) = gate.refusal(&headline, &slug) {
        let headline = Some(headline);
        return Err(Skipped { headline, refusal });
    }
    gate.accept(&headline, &slug);
    Ok(NewHeadline {
        headline,
        slug,
        brief,
        keyword: keyword.map(kept_keyword),
        origin: HeadlineOrigin::Added,
        state: HeadlineState::Scheduled,
        evidence: None,
    })
}

/// A text without the spaces at its ends, and with one space wherever it has more.
pub(crate) fn single_spaced(text: &str) -> String {
    let parts = text.split(is_space).filter(|part| !part.is_empty());
    parts.collect::<Vec<&str>>().join(" ")
}

/// A text that may be missing, null or empty. Anything else is an error.
fn optional_text(sent: Option<&Value>) -> Result<Option<String>, ()> {
    match sent {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(filled(text)),
        Some(_) => Err(()),
    }
}

/// The text without the spaces at its ends, if it says anything.
pub(crate) fn filled(text: &str) -> Option<String> {
    let text = trim(text);
    (!text.is_empty()).then(|| text.to_owned())
}

/// The keyword, cut to what is kept without splitting a character.
pub(crate) fn kept_keyword(keyword: String) -> String {
    if utf16_units(&keyword) <= KEYWORD {
        return keyword;
    }
    let mut units = 0;
    let fits = |one: &char| {
        units += one.len_utf16();
        units <= KEYWORD
    };
    keyword.chars().take_while(fits).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::settings::Choices;

    fn add(item: Value) -> Result<NewHeadline, Skipped> {
        let mut gate = Gate::new(Vec::new(), &Choices::default());
        let Value::Object(item) = item else {
            unreachable!("every item of these tests is an object");
        };
        added(&item, &mut gate)
    }

    fn skipped(item: Value) -> (Option<String>, Rule, String) {
        let skipped = add(item).expect_err("skipped");
        (
            skipped.headline,
            skipped.refusal.rule,
            skipped.refusal.reason,
        )
    }

    #[test]
    fn an_item_that_cannot_be_read_says_why() {
        let gift = || Some("Gift cards".to_owned());
        let long = "x".repeat(161);
        let brief = "b".repeat(5001);
        for (item, headline, rule, reason) in [
            (
                json!({ "headline": "Gift cards", "tone": "warm" }),
                None,
                Rule::InvalidItem,
                "Unknown field tone.",
            ),
            (
                json!({ "slug": "gift-cards" }),
                None,
                Rule::EmptyHeadline,
                "Give each item a headline.",
            ),
            (
                json!({ "headline": 7 }),
                None,
                Rule::EmptyHeadline,
                "Give each item a headline.",
            ),
            (
                json!({ "headline": "   " }),
                None,
                Rule::EmptyHeadline,
                "Give the headline some words.",
            ),
            (
                json!({ "headline": " 2026  ? " }),
                Some("2026 ?".to_owned()),
                Rule::EmptyHeadline,
                "Give the headline some words.",
            ),
            (
                json!({ "headline": long }),
                Some(long.clone()),
                Rule::HeadlineTooLong,
                "Keep the headline within 160 characters.",
            ),
            (
                json!({ "headline": "Gift cards", "brief": 1 }),
                gift(),
                Rule::InvalidItem,
                "Brief and keyword are text.",
            ),
            (
                json!({ "headline": "Gift cards", "brief": brief }),
                gift(),
                Rule::BriefTooLong,
                "Keep the brief within 5000 characters.",
            ),
            (
                json!({ "headline": "Gift cards", "slug": "Gift Cards" }),
                gift(),
                Rule::InvalidSlug,
                "Give a slug of lowercase letters, digits and single hyphens.",
            ),
            (
                json!({ "headline": "Gift cards", "slug": null }),
                gift(),
                Rule::InvalidSlug,
                "Give a slug of lowercase letters, digits and single hyphens.",
            ),
        ] {
            assert_eq!(skipped(item), (headline, rule, reason.to_owned()));
        }
    }

    #[test]
    fn an_added_headline_is_tidied_and_goes_to_the_queue() {
        let item =
            json!({ "headline": "  Gift \n cards ", "brief": "  ", "keyword": " gift card " });
        let headline = add(item).expect("added");
        let expected = NewHeadline {
            headline: "Gift cards".to_owned(),
            slug: "gift-cards".to_owned(),
            brief: None,
            keyword: Some("gift card".to_owned()),
            origin: HeadlineOrigin::Added,
            state: HeadlineState::Scheduled,
            evidence: None,
        };
        assert_eq!(headline, expected);
    }

    #[test]
    fn lengths_count_as_the_web_page_counts_them_and_a_cut_keeps_characters_whole() {
        let faces = "😀".repeat(80);
        assert!(add(json!({ "headline": format!("a{faces}") })).is_err());
        let keyword = format!("a{}", "😀".repeat(120));
        let kept = kept_keyword(keyword);
        assert_eq!(kept.chars().count(), 100);
        assert_eq!(utf16_units(&kept), 199);
    }
}
