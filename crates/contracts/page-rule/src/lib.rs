// SPDX-License-Identifier: Apache-2.0
//! The seam for rules that judge one page, `page.rule@1`. The page audit asks them about every page it read.
//!
//! A rule looks at the page it is given and at nothing else: it calls nobody and never gets a credential. A plugin
//! says which rules it has and which of them run only when a person chose them; the same marks stand on the offers of
//! its manifest, from which the form of the audit lists the rules to choose from ([`opt_in_rules`]).
//!
//! The audit reaches the rules through [`PageRuleBook`], which keeps the rules around a call: a rule to choose runs only
//! when it was chosen, the address, the id of the rule and the method stand in every finding whatever the rule wrote
//! there, and all rules together add at most [`MOST_FINDINGS`] findings to a fetched page. A plugin whose rules cannot be
//! told apart from others is left out, and the audit goes on with the rest.

mod book;
#[cfg(feature = "testing")]
pub mod testing;

pub use book::{
    DUPLICATE_RULE, LeftOut, MOST_FINDINGS, PageRuleBook, TOO_MANY_FINDINGS, TooManyFindings,
};

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Contract as _, Nothing};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_research_provider_api::{Observation, Priority, Project};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The name of the list of rules to choose from, as a field of a form asks the host for it.
pub const OPT_IN_LIST: &str = "page-rules.opt-in";

/// How a page came to the audit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PageMethod {
    /// A person pasted it.
    Snapshot,
    /// The audit fetched it.
    Http,
}

impl PageMethod {
    /// The word a finding carries.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Snapshot => "snapshot",
            Self::Http => "http",
        }
    }
}

/// A page a rule judges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RulePage {
    /// Its address, after redirects.
    pub url: String,
    /// Its source.
    pub html: String,
    /// How it came to the audit.
    pub method: PageMethod,
    /// The project the audit runs for: its domain, market and language, and nothing of the workspace.
    pub project: Project,
}

/// One rule of a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PageRule {
    /// Its id, which findings and saved work name: small letters, digits and dashes.
    pub id: String,
    /// Whether it runs only when a person chose it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub opt_in: bool,
}

/// The rules of a plugin, in the order they run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PageRuleList {
    /// The rules.
    pub rules: Vec<PageRule>,
}

/// A page with the rules to run on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Inspection {
    /// The page.
    pub page: RulePage,
    /// The ids of the rules, each one of the plugin's own.
    pub rules: Vec<String>,
}

/// What to do about a finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Advice {
    /// What to do.
    pub title: String,
    /// Why.
    pub reason: String,
    /// How urgent it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
}

/// One thing a rule saw on the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Finding {
    /// What it saw. The audit writes the address of the page, the id of the rule and the method into it.
    pub observation: Observation,
    /// What to do about it, if anything. The finding is its evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Advice>,
}

/// What one rule found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuleFindings {
    /// The rule.
    pub rule: String,
    /// What it found, in the order a person reads it.
    pub findings: Vec<Finding>,
}

/// What the rules that were asked for found, one entry for each, in the order they were asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Inspected {
    /// The findings of each rule.
    pub rules: Vec<RuleFindings>,
}

contract! {
    /// Rules that judge one page. Every plugin that fills it adds rules of its own, and a page audit asks all of them.
    ///
    /// A rule reads only the page: it calls nobody and gets no credential, so the same page always gets the same
    /// findings. It answers a permanent error only for a page it cannot judge at all.
    pub trait PageRules = "page.rule" @ 1, Contribution {
        /// The rules of the plugin, with those that run only when a person chose them marked.
        fn rules(Nothing) -> PageRuleList as "rules", resend Safe;
        /// Judges a page by the rules that are named, and by no other.
        fn inspect(Inspection) -> Inspected as "inspect", resend Safe;
    }
}

/// The rules a person can choose, by the offers of these manifests: what a form shows for the list [`OPT_IN_LIST`].
pub fn opt_in_rules<'a>(manifests: impl IntoIterator<Item = &'a Manifest>) -> Vec<String> {
    let contract = <dyn PageRules>::CONTRACT;
    let provided = manifests
        .into_iter()
        .flat_map(|manifest| manifest.provides.iter());
    let ours = provided.filter(|one| one.contract == contract);
    let offers = ours.flat_map(|one| one.offers.iter());
    let chosen = offers.filter(|offer| offer.opt_in);
    chosen.map(|offer| offer.key.clone()).collect()
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::PluginId;
    use ever_pinler_plugin_api::Version;
    use ever_pinler_plugin_api::manifest::Offer;
    use serde_json::json;

    use super::*;

    #[test]
    fn the_form_lists_the_rules_to_choose_and_no_other() {
        let plugin = |id| Manifest::plugin(id, "Rules", "Judges.", Version::new(0, 1, 0));
        let two = plugin(PluginId::from_static("example.rules.two")).offers::<dyn PageRules>(vec![
            Offer::new("always", "Runs on every page."),
            Offer::new("chosen", "Runs when it was chosen.").opt_in(),
        ]);
        let none = plugin(PluginId::from_static("example.rules.none"));
        let one = plugin(PluginId::from_static("example.rules.one"))
            .offers::<dyn PageRules>(vec![Offer::new("also-chosen", "The same.").opt_in()]);
        assert_eq!(opt_in_rules([&two, &none, &one]), ["chosen", "also-chosen"]);
    }

    #[test]
    fn a_page_goes_to_a_rule_without_anything_of_the_workspace() {
        let page = RulePage {
            url: "https://example.com/".to_owned(),
            html: "<p>Hello</p>".to_owned(),
            method: PageMethod::Http,
            project: Project {
                domain: "example.com".to_owned(),
                market: "GB".to_owned(),
                language: "en".to_owned(),
            },
        };
        let sent = Inspection {
            page,
            rules: vec!["answer-structure".to_owned()],
        };
        let expected = json!({
            "page": {
                "url": "https://example.com/",
                "html": "<p>Hello</p>",
                "method": "http",
                "project": { "domain": "example.com", "market": "GB", "language": "en" },
            },
            "rules": ["answer-structure"],
        });
        assert_eq!(serde_json::to_value(sent).expect("JSON"), expected);
        assert_eq!(PageMethod::Http.word(), "http");
        assert_eq!(PageMethod::Snapshot.word(), "snapshot");
    }
}
