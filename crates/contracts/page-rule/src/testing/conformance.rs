// SPDX-License-Identifier: Apache-2.0
//! What every plugin of page rules holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_rule_plugin() {
//!     conformance::rules(&StructureBench).await;
//! }
//! ```

use std::sync::Arc;

use ever_pinler_core::contract::{Call, Contract as _, Nothing};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_research_provider_api::{Observation, Project, Recommendation, RunResult};
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{Inspection, PageMethod, PageRule, PageRuleBook, PageRules, RulePage};

/// One page the rules judge.
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    /// What it shows, for the message of a failure.
    pub name: String,
    /// The page.
    pub page: RulePage,
    /// The rule a person chose.
    pub chosen: Option<String>,
    /// What the audit keeps of the rules, with the address, the rule and the method in every finding.
    pub finds: RunResult,
}

/// What the suite needs of the plugin it tests.
pub trait Bench: Send + Sync {
    /// The rules under test.
    fn rules(&self) -> Arc<dyn PageRules>;

    /// The manifest of their plugin.
    fn manifest(&self) -> Manifest;

    /// The pages they judge.
    fn cases(&self) -> Vec<Case>;
}

/// A page of a made-up site.
#[must_use]
pub fn sample_page(html: &str, method: PageMethod) -> RulePage {
    RulePage {
        url: "https://salon.example.com/".to_owned(),
        html: html.to_owned(),
        method,
        project: Project {
            domain: "salon.example.com".to_owned(),
            market: "GB".to_owned(),
            language: "en".to_owned(),
        },
    }
}

/// The part of a recorded audit that one rule found, with the evidence of its recommendations counted inside it.
#[must_use]
pub fn found_by(rule: &str, audit: &RunResult) -> RunResult {
    let all = (0_u64..).zip(&audit.observations);
    let own = all.filter(|(_, one)| {
        let details = one.details.as_ref();
        let known = details.and_then(|details| details.get("rule"));
        known.is_some_and(|known| known == rule)
    });
    let (places, observations): (Vec<u64>, Vec<Observation>) =
        own.map(|(place, one)| (place, one.clone())).unzip();
    let recommendations = audit.recommendations.iter().filter_map(|one| {
        let place = |evidence: &u64| places.iter().position(|known| known == evidence);
        let evidence = one
            .evidence
            .iter()
            .map(|one| place(one).map(|at| at as u64));
        Some(Recommendation {
            evidence: evidence.collect::<Option<Vec<u64>>>()?,
            ..one.clone()
        })
    });
    RunResult {
        recommendations: recommendations.collect(),
        observations,
        cost: None,
    }
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

/// Runs the whole suite against one plugin, in both forms.
pub async fn rules(bench: &dyn Bench) {
    assert!(!bench.cases().is_empty(), "the suite needs a page to judge");
    for (form, rules) in both_forms::<dyn PageRules>(bench.rules()) {
        let known = it_says_what_its_manifest_offers(&*rules, &bench.manifest(), form).await;
        // An audit leaves such a plugin out and goes on. Here it fails, so none of ours gets that far.
        let book = PageRuleBook::read(&call(), vec![Arc::clone(&rules)]).await;
        assert_eq!(book.left_out(), [], "{form:?}: every rule has a proper id");
        for case in bench.cases() {
            it_judges_the_page_the_same_each_time(&book, &case, form).await;
            it_answers_only_what_it_is_asked(&*rules, &known, &case, form).await;
        }
    }
}

async fn it_says_what_its_manifest_offers(
    rules: &dyn PageRules,
    manifest: &Manifest,
    form: Form,
) -> Vec<PageRule> {
    let said = rules.rules(&call(), Nothing {}).await.expect("its rules");
    assert!(
        !said.rules.is_empty(),
        "{form:?}: a plugin of rules has rules"
    );
    let contract = <dyn PageRules>::CONTRACT;
    let provided = manifest.provides.iter();
    let ours = provided.filter(|one| one.contract == contract);
    let offered: Vec<PageRule> = ours
        .flat_map(|one| one.offers.iter())
        .map(|offer| PageRule {
            id: offer.key.clone(),
            opt_in: offer.opt_in,
        })
        .collect();
    assert_eq!(
        said.rules, offered,
        "{form:?}: the form lists the rules by the manifest, so both say the same"
    );
    said.rules
}

async fn it_judges_the_page_the_same_each_time(book: &PageRuleBook, case: &Case, form: Form) {
    let name = &case.name;
    for time in ["first", "second"] {
        let mut result = RunResult::default();
        let chosen = case.chosen.as_deref();
        let judged = book.inspect(&call(), &case.page, chosen, &mut result).await;
        assert_eq!(judged, Ok(Vec::new()), "{form:?} {name}");
        assert!(result.evidence_holds(), "{form:?} {name}");
        assert_eq!(result, case.finds, "{form:?} {name}, the {time} time");
    }
}

/// Each rule alone, and none: a plugin that judges by a rule nobody named would run a rule nobody chose.
async fn it_answers_only_what_it_is_asked(
    rules: &dyn PageRules,
    known: &[PageRule],
    case: &Case,
    form: Form,
) {
    let alone = known.iter().map(|rule| vec![rule.id.clone()]);
    for asked in alone.chain([Vec::new()]) {
        let inspection = Inspection {
            page: case.page.clone(),
            rules: asked.clone(),
        };
        let inspected = rules.inspect(&call(), inspection).await;
        let inspected = inspected.unwrap_or_else(|error| panic!("{form:?} {asked:?}: {error:?}"));
        let answered: Vec<String> = inspected.rules.into_iter().map(|one| one.rule).collect();
        assert_eq!(answered, asked, "{form:?} {}", case.name);
    }
}
