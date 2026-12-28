// SPDX-License-Identifier: Apache-2.0
//! What the structured data of a page says about its articles and its questions with answers.
//!
//! The rule runs only when a person chose it. It reads the JSON-LD blocks of a page ([`blocks`]) and tells for each
//! article, question and answer which of its fields hold a text ([`walk`]). It claims only what a node says itself: what
//! it could not read, and why, stands in the first finding.

mod blocks;
mod fields;
mod walk;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_page_reader::Waits;
use ever_pinler_page_reader::html::Tree;
use ever_pinler_page_rule_api::{
    Finding, Inspected, Inspection, PageRule, PageRuleList, PageRules, RuleFindings,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Offer};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// The id of the rule, which saved findings and saved work name.
pub const RULE: &str = "structured-page-evidence";

/// The plugin, which is its one rule.
#[derive(Debug, Clone, Copy, Default)]
pub struct StructuredPage;

#[async_trait]
impl Plugin for StructuredPage {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.rule.structured-page"),
            "Structured data of articles and questions",
            "Tells which fields of the articles, questions and answers in the structured data of a page hold a text.",
            Version::new(0, 1, 0),
        )
        .offers::<dyn PageRules>(vec![
            Offer::new(
                RULE,
                "Reads the articles, questions and answers in the structured data of a page.",
            )
            .opt_in(),
        ])
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn PageRules>(|_| Ok(Arc::new(Self)));
    }
}

#[async_trait]
impl PageRules for StructuredPage {
    async fn rules(&self, _: &Call, _: Nothing) -> Answer<PageRuleList> {
        let rule = PageRule {
            id: RULE.to_owned(),
            opt_in: true,
        };
        Ok(PageRuleList { rules: vec![rule] })
    }

    async fn inspect(&self, _: &Call, inspection: Inspection) -> Answer<Inspected> {
        let Inspection { page, rules } = inspection;
        let mut judged = Vec::new();
        for rule in rules.into_iter().filter(|rule| rule == RULE) {
            let findings = judge(&page.html)?;
            judged.push(RuleFindings { rule, findings });
        }
        Ok(Inspected { rules: judged })
    }
}

fn judge(html: &str) -> Answer<Vec<Finding>> {
    let tree = Tree::read(html, &Waits::from_now());
    let tree = tree.ok_or_else(|| {
        CallError::permanent(
            "page_too_deep",
            "the page takes too long to read into its tree, or its tree grows too large",
        )
    })?;
    Ok(walk::of(&tree))
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        assert_eq!(registration_problems(&StructuredPage), Vec::<String>::new());
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        let manifest = StructuredPage.manifest();
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }
}
