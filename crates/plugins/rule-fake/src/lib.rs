// SPDX-License-Identifier: Apache-2.0
//! Page rules and recommendation rules written in a file, for tests.
//!
//! A page rule finds a word in the source of a page. A recommendation rule finds a kind of observation in a result,
//! and says one thing about each. They call nobody. The plugin carries the fake mark, so a hosted server refuses to start
//! with it.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_page_rule_api::{
    Advice, Finding, Inspected, Inspection, PageRule, PageRuleList, PageRules, RuleFindings,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Offer};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_recommendation_rule_api::{Added, Evaluation, RecommendationRules};
use ever_pinler_research_provider_api::{Observation, Observed, Recommendation};
use serde::Deserialize;

/// The file of the built-in fake.
pub const RULES: &str = include_str!("../fixtures/rules.json");

/// The kind of what a page rule finds.
pub const FOUND: &str = "made-up-finding";

/// A page rule that finds a word.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WordRule {
    /// Its id.
    pub id: String,
    /// Whether it runs only when a person chose it.
    #[serde(default)]
    pub opt_in: bool,
    /// The word it finds in the source of a page, in this case.
    pub word: String,
    /// What a person reads.
    pub label: String,
    /// What to do about it.
    #[serde(default)]
    pub action: Option<Advice>,
}

impl WordRule {
    /// How often the word stands in the page, when it does.
    fn judge(&self, html: &str) -> Vec<Finding> {
        let count = html.matches(self.word.as_str()).count();
        if count == 0 {
            return Vec::new();
        }
        vec![Finding {
            observation: Observation {
                kind: FOUND.to_owned(),
                label: self.label.clone(),
                value: Some(Observed::Number(count.into())),
                url: None,
                details: None,
            },
            action: self.action.clone(),
        }]
    }
}

/// A recommendation rule that finds a kind of observation.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindRule {
    /// The kind.
    pub kind: String,
    /// What it says about each.
    pub action: Advice,
}

/// A whole file.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleFile {
    /// The page rules.
    #[serde(default)]
    pub page_rules: Vec<WordRule>,
    /// The recommendation rules.
    #[serde(default)]
    pub recommendation_rules: Vec<KindRule>,
}

/// The rules of one file, and the plugin around them.
#[derive(Debug, Clone)]
pub struct RuleFake(Arc<RuleFile>);

impl RuleFake {
    /// The rules this text describes.
    ///
    /// # Errors
    ///
    /// When it is no file of rules.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let file = serde_json::from_str(text).map_err(|error| error.to_string())?;
        Ok(Self(Arc::new(file)))
    }

    /// The built-in rules.
    ///
    /// # Errors
    ///
    /// When the file of this crate is wrong, which its tests show.
    pub fn built_in() -> Result<Self, String> {
        Self::from_file(RULES)
    }
}

#[async_trait]
impl PageRules for RuleFake {
    async fn rules(&self, _: &Call, _: Nothing) -> Answer<PageRuleList> {
        let rules = self.0.page_rules.iter().map(|rule| PageRule {
            id: rule.id.clone(),
            opt_in: rule.opt_in,
        });
        Ok(PageRuleList {
            rules: rules.collect(),
        })
    }

    async fn inspect(&self, _: &Call, inspection: Inspection) -> Answer<Inspected> {
        let Inspection { page, rules } = inspection;
        let judged = rules.into_iter().filter_map(|id| {
            let rule = self.0.page_rules.iter().find(|rule| rule.id == id)?;
            let findings = rule.judge(&page.html);
            Some(RuleFindings { rule: id, findings })
        });
        Ok(Inspected {
            rules: judged.collect(),
        })
    }
}

#[async_trait]
impl RecommendationRules for RuleFake {
    async fn evaluate(&self, _: &Call, evaluation: Evaluation) -> Answer<Added> {
        let mut recommendations = Vec::new();
        for rule in &self.0.recommendation_rules {
            let observations = (0..).zip(&evaluation.result.observations);
            let of_kind = observations.filter(|(_, one)| one.kind == rule.kind);
            recommendations.extend(of_kind.map(|(place, _)| Recommendation {
                priority: rule.action.priority,
                title: rule.action.title.clone(),
                reason: rule.action.reason.clone(),
                evidence: vec![place],
            }));
        }
        Ok(Added { recommendations })
    }
}

#[async_trait]
impl Plugin for RuleFake {
    fn manifest(&self) -> Manifest {
        let offers = self.0.page_rules.iter().map(|rule| {
            let offer = Offer::new(rule.id.clone(), format!("Finds \"{}\".", rule.word));
            if rule.opt_in { offer.opt_in() } else { offer }
        });
        Manifest::plugin(
            PluginId::from_static("ever.rule.fake"),
            "Made-up rules",
            "Judges pages and results by rules written in a file, for tests.",
            Version::new(0, 1, 0),
        )
        .offers::<dyn PageRules>(offers.collect())
        .provides::<dyn RecommendationRules>()
        .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        let page_rules = self.clone();
        registrar.provide::<dyn PageRules>(move |_| Ok(Arc::new(page_rules.clone())));
        let rules = self.clone();
        registrar.provide::<dyn RecommendationRules>(move |_| Ok(Arc::new(rules.clone())));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        let plugin = RuleFake::built_in().expect("the file of the crate");
        assert_eq!(registration_problems(&plugin), Vec::<String>::new());
        let manifest = plugin.manifest();
        assert!(manifest.fake);
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }

    #[test]
    fn a_file_with_a_member_nobody_knows_is_refused() {
        let file = r#"{ "page_rules": [{ "id": "a-rule", "word": "a", "label": "A", "when": "always" }] }"#;
        let refused = RuleFake::from_file(file).expect_err("an unknown member");
        assert!(refused.starts_with("unknown field `when`"), "{refused}");
    }
}
