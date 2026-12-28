// SPDX-License-Identifier: Apache-2.0
//! The checks every new headline meets, whoever proposes it.

use std::collections::{HashMap, HashSet};

use ever_pinler_text_rules::limits::content::{OPEN_HEADLINES, SLUG};
use ever_pinler_text_rules::words::{first_mention, text_key, words};
use serde::Serialize;
use utoipa::ToSchema;

use crate::settings::Choices;

pub(crate) const NO_WORDS: &str = "Give the headline some words.";

/// The rule a skipped headline broke.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Rule {
    InvalidItem,
    EmptyHeadline,
    HeadlineTooLong,
    BriefTooLong,
    InvalidSlug,
    AvoidedTopic,
    ExcludedCompetitor,
    DuplicateInRequest,
    DuplicateHeadline,
    DuplicateYearVariant,
    DuplicateSlug,
    LimitReached,
}

impl Rule {
    /// The rule as the API and other modules name it.
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::InvalidItem => "invalid-item",
            Self::EmptyHeadline => "empty-headline",
            Self::HeadlineTooLong => "headline-too-long",
            Self::BriefTooLong => "brief-too-long",
            Self::InvalidSlug => "invalid-slug",
            Self::AvoidedTopic => "avoided-topic",
            Self::ExcludedCompetitor => "excluded-competitor",
            Self::DuplicateInRequest => "duplicate-in-request",
            Self::DuplicateHeadline => "duplicate-headline",
            Self::DuplicateYearVariant => "duplicate-year-variant",
            Self::DuplicateSlug => "duplicate-slug",
            Self::LimitReached => "limit-reached",
        }
    }
}

/// Why a headline does not join the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub(crate) rule: Rule,
    /// What a person reads.
    pub(crate) reason: String,
}

impl Refusal {
    pub(crate) fn new(rule: Rule, reason: impl Into<String>) -> Self {
        Self {
            rule,
            reason: reason.into(),
        }
    }
}

/// An open headline, as far as the gate looks at it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenHeadline {
    pub(crate) headline: String,
    pub(crate) text_key: String,
    pub(crate) slug: String,
}

/// The open headlines of a project with its settings, and the headlines that passed in this request.
#[derive(Debug, Clone, Default)]
pub(crate) struct Gate {
    avoid: Vec<String>,
    excluded_competitors: Vec<String>,
    /// The wording of each open headline, by its key.
    wordings: HashMap<String, String>,
    slugs: HashSet<String>,
    passed_keys: HashSet<String>,
    passed_slugs: HashSet<String>,
    open: usize,
}

impl Gate {
    pub(crate) fn new(open: Vec<OpenHeadline>, settings: &Choices) -> Self {
        let mut gate = Self {
            avoid: settings.avoid.clone(),
            excluded_competitors: settings.excluded_competitors.clone(),
            open: open.len(),
            ..Self::default()
        };
        for one in open {
            gate.wordings.insert(one.text_key, one.headline);
            gate.slugs.insert(one.slug);
        }
        gate
    }

    /// The first rule the headline breaks. None: it may join the plan.
    pub(crate) fn refusal(&self, headline: &str, slug: &str) -> Option<Refusal> {
        let key = text_key(headline);
        if key.is_empty() {
            return Some(Refusal::new(Rule::EmptyHeadline, NO_WORDS));
        }
        if let Some(topic) = first_mention(headline, &self.avoid) {
            let reason = format!("The settings avoid \"{topic}\".");
            return Some(Refusal::new(Rule::AvoidedTopic, reason));
        }
        if let Some(name) = first_mention(headline, &self.excluded_competitors) {
            let reason = format!("The settings exclude \"{name}\".");
            return Some(Refusal::new(Rule::ExcludedCompetitor, reason));
        }
        if self.passed_keys.contains(&key) || self.passed_slugs.contains(slug) {
            let reason = "The same headline or slug appears earlier in this request.";
            return Some(Refusal::new(Rule::DuplicateInRequest, reason));
        }
        if let Some(planned) = self.wordings.get(&key) {
            return Some(planned_already(planned, headline));
        }
        if self.slugs.contains(slug) {
            let reason = format!("Another open headline uses the slug {slug}.");
            return Some(Refusal::new(Rule::DuplicateSlug, reason));
        }
        if self.open >= OPEN_HEADLINES {
            let reason = format!("A project holds at most {OPEN_HEADLINES} open headlines.");
            return Some(Refusal::new(Rule::LimitReached, reason));
        }
        None
    }

    /// Whether an open headline, or one that passed in this request, has the slug.
    pub(crate) fn slug_in_use(&self, slug: &str) -> bool {
        self.slugs.contains(slug) || self.passed_slugs.contains(slug)
    }

    /// Counts a headline that passed.
    pub(crate) fn accept(&mut self, headline: &str, slug: &str) {
        self.passed_keys.insert(text_key(headline));
        self.passed_slugs.insert(slug.to_owned());
        self.open += 1;
    }
}

/// The same topic is planned: in the same words, or for another year.
fn planned_already(planned: &str, headline: &str) -> Refusal {
    if words(planned) == words(headline) {
        let reason = format!("The queue already has \"{planned}\".");
        return Refusal::new(Rule::DuplicateHeadline, reason);
    }
    let reason = format!("The queue already has \"{planned}\" for another year.");
    Refusal::new(Rule::DuplicateYearVariant, reason)
}

/// Lowercase letters, digits and single hyphens between them, 100 at most.
pub(crate) fn is_slug(text: &str) -> bool {
    let is_part = |part: &str| {
        let mut letters = part.bytes();
        !part.is_empty() && letters.all(|one| one.is_ascii_lowercase() || one.is_ascii_digit())
    };
    text.len() <= SLUG && text.split('-').all(is_part)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(headline: &str, slug: &str) -> OpenHeadline {
        OpenHeadline {
            headline: headline.to_owned(),
            text_key: text_key(headline),
            slug: slug.to_owned(),
        }
    }

    fn gate() -> Gate {
        let settings = Choices {
            avoid: vec!["medical advice".to_owned()],
            excluded_competitors: vec!["Acme Booking".to_owned()],
            ..Choices::default()
        };
        let planned = vec![open("Best booking apps for salons 2025", "booking-apps")];
        Gate::new(planned, &settings)
    }

    fn broken(gate: &Gate, headline: &str, slug: &str) -> Option<(Rule, String)> {
        let refusal = gate.refusal(headline, slug);
        refusal.map(|refusal| (refusal.rule, refusal.reason))
    }

    #[test]
    fn each_rule_has_its_code_and_its_sentence() {
        let gate = gate();
        for (headline, slug, rule, reason) in [
            (
                "2026!",
                "a",
                Rule::EmptyHeadline,
                "Give the headline some words.",
            ),
            (
                "Medical advice for stylists",
                "a",
                Rule::AvoidedTopic,
                "The settings avoid \"medical advice\".",
            ),
            (
                "ACME booking alternatives",
                "a",
                Rule::ExcludedCompetitor,
                "The settings exclude \"Acme Booking\".",
            ),
            (
                "best booking apps for salons, 2025",
                "a",
                Rule::DuplicateHeadline,
                "The queue already has \"Best booking apps for salons 2025\".",
            ),
            (
                "Best booking apps for salons 2027",
                "a",
                Rule::DuplicateYearVariant,
                "The queue already has \"Best booking apps for salons 2025\" for another year.",
            ),
            (
                "Refund rules",
                "booking-apps",
                Rule::DuplicateSlug,
                "Another open headline uses the slug booking-apps.",
            ),
        ] {
            assert_eq!(serde_json::json!(rule), rule.code());
            let found = broken(&gate, headline, slug);
            assert_eq!(found, Some((rule, reason.to_owned())), "{headline}");
        }
        assert_eq!(broken(&gate, "Refund rules", "refund-rules"), None);
    }

    #[test]
    fn a_headline_that_passed_counts_for_the_rest_of_the_request() {
        let mut gate = gate();
        gate.accept("Refund rules 2026", "refunds");
        for (headline, slug) in [("Refund rules", "other"), ("Gift cards", "refunds")] {
            let refusal = gate.refusal(headline, slug).expect("a refusal");
            assert_eq!(refusal.rule, Rule::DuplicateInRequest, "{headline}");
        }
    }

    #[test]
    fn a_project_holds_5000_open_headlines() {
        let planned = (0..OPEN_HEADLINES).map(|one| open(&format!("topic {one}"), "a"));
        let mut gate = Gate::new(planned.skip(1).collect(), &Choices::default());
        assert_eq!(gate.refusal("One more", "one-more"), None);
        gate.accept("One more", "one-more");
        let refusal = gate.refusal("And another", "and-another").expect("full");
        assert_eq!(refusal.rule, Rule::LimitReached);
        let reason = "A project holds at most 5000 open headlines.";
        assert_eq!(refusal.reason, reason);
    }

    #[test]
    fn a_slug_has_lowercase_letters_digits_and_single_hyphens() {
        for good in ["a", "gift-cards-2026", &"a".repeat(100)] {
            assert!(is_slug(good), "{good}");
        }
        for bad in [
            "",
            "-a",
            "a-",
            "a--b",
            "Gift-cards",
            "gift cards",
            "é",
            "a\n",
            &"a".repeat(101),
        ] {
            assert!(!is_slug(bad), "{bad}");
        }
    }
}
