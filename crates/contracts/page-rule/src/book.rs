// SPDX-License-Identifier: Apache-2.0
//! What an audit asks page rules through: every rule of every plugin, with the rules the old audit kept around them.

use std::collections::HashSet;
use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_research_provider_api::{Recommendation, RunResult};
use serde_json::Value;

use crate::{Finding, Inspected, Inspection, PageMethod, PageRule, PageRules, RulePage};

/// The most findings all rules together add to a page the audit fetched. A pasted page has no such limit.
pub const MOST_FINDINGS: usize = 512;

/// Why the audit stops at a fetched page with more findings than that.
pub const TOO_MANY_FINDINGS: &str = "The individual page finding limit was reached.";

/// What the log keeps when a rule has no proper id, or an id another rule has.
pub const DUPLICATE_RULE: &str = "Incompatible or duplicate rule.";

/// The rules found more than [`MOST_FINDINGS`] things on a fetched page, so it was not judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{TOO_MANY_FINDINGS}")]
pub struct TooManyFindings;

/// A plugin with the rules it has.
#[derive(Clone)]
struct Entry {
    /// Its place among the plugins the book was made of.
    place: usize,
    plugin: Arc<dyn PageRules>,
    rules: Vec<PageRule>,
}

/// A plugin that judged nothing: none of its rules runs, or it failed on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    /// Its place among the plugins the book was made of.
    pub place: usize,
    /// What went wrong, for the log.
    pub why: CallError,
}

/// Every page rule an audit can ask, in the order of the plugins.
#[derive(Clone)]
pub struct PageRuleBook {
    entries: Vec<Entry>,
    left_out: Vec<LeftOut>,
}

impl std::fmt::Debug for PageRuleBook {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ids: Vec<&str> = self.rules().map(|rule| rule.id.as_str()).collect();
        formatter.debug_tuple("PageRuleBook").field(&ids).finish()
    }
}

/// A call that says nothing about the workspace or its accounts.
fn bare(call: &Call) -> Call {
    let mut bare = call.clone();
    bare.workspace = None;
    bare.connection = None;
    bare
}

fn is_id(id: &str) -> bool {
    let starts = id.starts_with(|first: char| first.is_ascii_lowercase());
    let fits =
        |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-';
    starts && id.len() > 1 && id.chars().all(fits)
}

/// Refuses rules without a proper id, and rules whose id is taken by another plugin or by one another.
fn check_ids(rules: &[PageRule], known: &HashSet<String>) -> Answer<()> {
    let mut own = HashSet::new();
    for rule in rules {
        let is_free = !known.contains(&rule.id) && own.insert(&rule.id);
        if !is_id(&rule.id) || !is_free {
            let log = format!("{DUPLICATE_RULE} {}", rule.id);
            return Err(CallError::permanent("invalid_rule", log));
        }
    }
    Ok(())
}

impl PageRuleBook {
    /// The rules of these plugins. Two rules with one id would make findings nobody can tell apart, so the first plugin
    /// keeps the id and the later one is left out whole. So is a plugin that cannot say which rules it has. One bad
    /// plugin must not stop every audit of an installation.
    pub async fn read(call: &Call, plugins: Vec<Arc<dyn PageRules>>) -> Self {
        let mut known = HashSet::new();
        let mut entries = Vec::with_capacity(plugins.len());
        let mut left_out = Vec::new();
        for (place, plugin) in plugins.into_iter().enumerate() {
            let said = plugin.rules(&bare(call), Nothing {}).await;
            let checked = said.and_then(|said| {
                check_ids(&said.rules, &known)?;
                Ok(said.rules)
            });
            match checked {
                Ok(rules) => {
                    known.extend(rules.iter().map(|rule| rule.id.clone()));
                    entries.push(Entry {
                        place,
                        plugin,
                        rules,
                    });
                }
                Err(why) => left_out.push(LeftOut { place, why }),
            }
        }
        Self { entries, left_out }
    }

    /// The plugins the audit goes on without. Whoever made the book names them where a person who can mend them looks.
    #[must_use]
    pub fn left_out(&self) -> &[LeftOut] {
        &self.left_out
    }

    fn rules(&self) -> impl Iterator<Item = &PageRule> {
        self.entries.iter().flat_map(|entry| entry.rules.iter())
    }

    /// Whether a person can choose this rule.
    #[must_use]
    pub fn can_choose(&self, id: &str) -> bool {
        self.rules().any(|rule| rule.opt_in && rule.id == id)
    }

    /// Asks every rule about a page and adds what they found to the result of the audit. A rule that runs only when a
    /// person chose it is asked only when it is the chosen one.
    ///
    /// The answer names every plugin that failed, or that answered for other rules than it was asked. Such a plugin adds
    /// nothing to this page, and the others go on.
    ///
    /// # Errors
    ///
    /// When the rules found too much on a fetched page. The result then holds a part of the findings, and the audit drops
    /// the page as a whole.
    pub async fn inspect(
        &self,
        call: &Call,
        page: &RulePage,
        chosen: Option<&str>,
        result: &mut RunResult,
    ) -> Result<Vec<LeftOut>, TooManyFindings> {
        let mut count = 0;
        let mut left_out = Vec::new();
        for entry in &self.entries {
            let runs = |rule: &&PageRule| !rule.opt_in || chosen == Some(rule.id.as_str());
            let asked: Vec<String> = entry
                .rules
                .iter()
                .filter(runs)
                .map(|rule| rule.id.clone())
                .collect();
            if asked.is_empty() {
                continue;
            }
            let inspection = Inspection {
                page: page.clone(),
                rules: asked.clone(),
            };
            let inspected = entry.plugin.inspect(&bare(call), inspection).await;
            let checked = inspected.and_then(|said| check_answered(&asked, said));
            let inspected = match checked {
                Ok(inspected) => inspected,
                Err(why) => {
                    let place = entry.place;
                    left_out.push(LeftOut { place, why });
                    continue;
                }
            };
            count += inspected
                .rules
                .iter()
                .map(|one| one.findings.len())
                .sum::<usize>();
            if page.method == PageMethod::Http && count > MOST_FINDINGS {
                return Err(TooManyFindings);
            }
            for one in inspected.rules {
                for finding in one.findings {
                    add(result, page, &one.rule, finding);
                }
            }
        }
        Ok(left_out)
    }
}

/// Refuses an answer that holds a rule nobody asked for, or leaves one out.
fn check_answered(asked: &[String], inspected: Inspected) -> Answer<Inspected> {
    let answered = inspected.rules.iter().map(|one| &one.rule);
    if answered.eq(asked) {
        return Ok(inspected);
    }
    let log = format!("the rules {asked:?} were asked for, and others answered");
    Err(CallError::permanent("wrong_rules", log))
}

/// Adds a finding with the address of the page, the rule and the method, over whatever the rule wrote there. Its action
/// becomes a recommendation that points at it.
fn add(result: &mut RunResult, page: &RulePage, rule: &str, finding: Finding) {
    let mut observation = finding.observation;
    observation.url = Some(page.url.clone());
    let details = observation.details.get_or_insert_default();
    details.insert("rule".to_owned(), Value::from(rule));
    details.insert("method".to_owned(), Value::from(page.method.word()));
    let place = result.observations.len() as u64;
    result.observations.push(observation);
    if let Some(action) = finding.action {
        result.recommendations.push(Recommendation {
            priority: action.priority,
            title: action.title,
            reason: action.reason,
            evidence: vec![place],
        });
    }
}
