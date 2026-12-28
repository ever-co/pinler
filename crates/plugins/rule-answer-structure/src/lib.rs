// SPDX-License-Identifier: Apache-2.0
//! Finds the questions among the headings of a page, and those that have no answer below them.
//!
//! A heading of the second or third level that ends with a question mark is a question. What decides is the next element
//! beside it that holds a text: a heading there means that the question has no answer. Text that stands beside the
//! heading in no element of its own is not seen. The rule looks at the main part of a page, or at the whole body of one
//! without.
//!
//! Headings inside headings share their texts, so a small page could make the rule read and keep the same long text
//! thousands of times. It reads a page a few times over at most ([`Reading`]) and says so when it stopped.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_page_reader::Waits;
use ever_pinler_page_reader::html::{ElementRef, Tree, has_text};
use ever_pinler_page_rule_api::{
    Advice, Finding, Inspected, Inspection, MOST_FINDINGS, PageMethod, PageRule, PageRuleList,
    PageRules, RuleFindings, RulePage,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Offer};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_research_provider_api::{Observation, Observed, Priority};
use ever_pinler_text_rules::characters::{is_space, trim};
use serde_json::{Map, Value, json};

/// The id of the rule, which saved findings name.
pub const RULE: &str = "answer-structure";
/// How many questions are named with the count.
const EXAMPLES: usize = 8;
/// The most questions without an answer that are listed of a page a person pasted.
const MOST_LISTED: usize = 2_000;
/// How many signs of a heading are kept.
const LONGEST_TITLE: usize = 300;
/// How many times the length of a page the rule reads in its headings. One that nests none needs less than once.
const READS: usize = 4;
const HEADINGS: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];

/// The plugin, which is its one rule.
#[derive(Debug, Clone, Copy, Default)]
pub struct AnswerStructure;

#[async_trait]
impl Plugin for AnswerStructure {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.rule.answer-structure"),
            "Answers below questions",
            "Finds the questions among the headings of a page, and those without an answer below them.",
            Version::new(0, 1, 0),
        )
        .offers::<dyn PageRules>(vec![Offer::new(
            RULE,
            "Counts the questions among the headings and names those without an answer below them.",
        )])
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn PageRules>(|_| Ok(Arc::new(Self)));
    }
}

#[async_trait]
impl PageRules for AnswerStructure {
    async fn rules(&self, _: &Call, _: Nothing) -> Answer<PageRuleList> {
        let rule = PageRule {
            id: RULE.to_owned(),
            opt_in: false,
        };
        Ok(PageRuleList { rules: vec![rule] })
    }

    async fn inspect(&self, _: &Call, inspection: Inspection) -> Answer<Inspected> {
        let Inspection { page, rules } = inspection;
        let mut judged = Vec::new();
        for rule in rules.into_iter().filter(|rule| rule == RULE) {
            let findings = judge(&page)?;
            judged.push(RuleFindings { rule, findings });
        }
        Ok(Inspected { rules: judged })
    }
}

fn judge(page: &RulePage) -> Answer<Vec<Finding>> {
    let tree = Tree::read(&page.html, &Waits::from_now());
    let tree = tree.ok_or_else(|| {
        CallError::permanent(
            "page_too_deep",
            "the page takes too long to read into its tree, or its tree grows too large",
        )
    })?;
    let most = match page.method {
        // The audit refuses a fetched page with more findings than this, so no more are written.
        PageMethod::Http => MOST_FINDINGS,
        PageMethod::Snapshot => MOST_LISTED,
    };
    let mut reading = Reading {
        left: page.html.len().saturating_mul(READS),
    };
    let mut questions: u64 = 0;
    let mut examples = Vec::new();
    let mut found = Vec::new();
    let mut limits = Vec::new();
    let headings = tree.within_first(&["main", "article"], &["h2", "h3"]);
    for (before, heading) in headings.into_iter().enumerate() {
        let title = match reading.heading(heading) {
            Read::Question(title) => title,
            Read::Other => continue,
            Read::TooMuch => {
                limits.push(not_looked_at(before));
                break;
            }
        };
        questions += 1;
        if examples.len() < EXAMPLES {
            examples.push(title.clone());
        }
        if has_answer(heading) {
            continue;
        }
        if found.len() < most {
            found.push(unanswered(&title));
        } else if limits.is_empty() {
            limits.push(not_listed(most));
        }
    }
    let mut findings = vec![count(questions, &examples)];
    findings.append(&mut limits);
    findings.append(&mut found);
    Ok(findings)
}

/// What a heading turned out to be.
enum Read {
    /// A question, as much of its words as is kept.
    Question(String),
    Other,
    /// The rule has read as much as it may, so nobody knows.
    TooMuch,
}

/// How much of a page the rule may still read in its headings, in bytes of text and in nodes.
struct Reading {
    left: usize,
}

impl Reading {
    fn heading(&mut self, heading: ElementRef<'_>) -> Read {
        let mut title = String::new();
        let mut kept = 0;
        let mut last = ' ';
        let mut is_cut = false;
        for node in heading.descendants() {
            let text = node.value().as_text().map_or("", |text| &**text);
            let Some(left) = self.left.checked_sub(1 + text.len()) else {
                return Read::TooMuch;
            };
            self.left = left;
            for sign in text.chars() {
                let is_space = is_space(sign);
                if is_space && title.is_empty() {
                    continue;
                }
                if !is_space {
                    last = sign;
                }
                if kept < LONGEST_TITLE {
                    title.push(sign);
                    kept += 1;
                } else if !is_space {
                    is_cut = true;
                }
            }
        }
        if !matches!(last, '?' | '\u{ff1f}') {
            return Read::Other;
        }
        let mut title = trim(&title).to_owned();
        if is_cut {
            title.push('…');
        }
        Read::Question(title)
    }
}

/// Whether the next element beside a heading that holds a text is something else than a heading.
fn has_answer(heading: ElementRef<'_>) -> bool {
    let mut after = heading.next_siblings().filter_map(ElementRef::wrap);
    let next = after.find(|element| has_text(*element));
    next.is_some_and(|next| !HEADINGS.contains(&next.value().name()))
}

/// Says that the rule stopped before the end of the page.
fn not_looked_at(headings: usize) -> Finding {
    let text = format!(
        "Only the first {headings} headings were looked at. The page repeats too much text in headings inside other headings."
    );
    limit("Headings that were not looked at", text)
}

/// Says that the page has more questions without an answer than are listed.
fn not_listed(questions: usize) -> Finding {
    let text = format!("Only the first {questions} questions without an answer are listed.");
    limit("Questions that are not listed", text)
}

fn limit(label: &str, text: String) -> Finding {
    Finding {
        observation: observation(label, Observed::Text(text), None),
        action: None,
    }
}

fn count(questions: u64, examples: &[String]) -> Finding {
    let details = Map::from_iter([("examples".to_owned(), json!(examples))]);
    Finding {
        observation: observation(
            "Question headings",
            Observed::Number(questions.into()),
            Some(details),
        ),
        action: None,
    }
}

fn unanswered(title: &str) -> Finding {
    Finding {
        observation: observation(
            "Question without an adjacent answer",
            Observed::Text(title.to_owned()),
            None,
        ),
        action: Some(Advice {
            title: format!("Review the answer to “{title}”"),
            reason: "The captured question heading has no intervening text before the next heading or the end of the section. Check the visible page.".to_owned(),
            priority: Some(Priority::Medium),
        }),
    }
}

fn observation(label: &str, value: Observed, details: Option<Map<String, Value>>) -> Observation {
    Observation {
        kind: RULE.to_owned(),
        label: label.to_owned(),
        value: Some(value),
        url: None,
        details,
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        assert_eq!(
            registration_problems(&AnswerStructure),
            Vec::<String>::new()
        );
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        let manifest = AnswerStructure.manifest();
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }
}
