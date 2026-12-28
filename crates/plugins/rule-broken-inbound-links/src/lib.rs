// SPDX-License-Identifier: Apache-2.0
//! Says what to do when a supplier counted broken links to the site of a project.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_recommendation_rule_api::{Added, Evaluation, RecommendationRules};
use ever_pinler_research_provider_api::{Observation, Observed, Priority, Recommendation};

const KIND: &str = "link-metric";
const LABEL: &str = "broken backlinks";
/// How many counts get a recommendation of their own. A supplier that is asked for one site gives one.
const MOST: usize = 100;

/// The plugin, which is its one rule.
#[derive(Debug, Clone, Copy, Default)]
pub struct BrokenInboundLinks;

#[async_trait]
impl Plugin for BrokenInboundLinks {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.rule.broken-inbound-links"),
            "Broken inbound links",
            "Says what to do when a supplier counted broken links to the site.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn RecommendationRules>()
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn RecommendationRules>(|_| Ok(Arc::new(Self)));
    }
}

#[async_trait]
impl RecommendationRules for BrokenInboundLinks {
    async fn evaluate(&self, _: &Call, evaluation: Evaluation) -> Answer<Added> {
        let observations = (0..).zip(&evaluation.result.observations);
        let mut counts = observations.filter_map(|(place, observation)| {
            let count = broken_links(observation)?;
            Some((place, count))
        });
        let first = counts.by_ref().take(MOST);
        let mut recommendations: Vec<_> = first.map(|(place, count)| investigate(
            place,
            format!("The supplier reported {count} broken backlinks. Inspect the individual referring and destination URLs before changing redirects."),
        )).collect();
        if let Some((place, _)) = counts.next() {
            let others = 1 + counts.count();
            recommendations.push(investigate(
                place,
                format!("The supplier reported broken backlinks in {others} more rows. Only the first {MOST} have a recommendation of their own."),
            ));
        }
        Ok(Added { recommendations })
    }
}

fn investigate(place: u64, reason: String) -> Recommendation {
    Recommendation {
        priority: Some(Priority::Medium),
        title: "Investigate broken inbound links".to_owned(),
        reason,
        evidence: vec![place],
    }
}

/// How many broken links the supplier counted, as a person reads the number. None: it says nothing of them, or has none.
fn broken_links(observation: &Observation) -> Option<String> {
    let is_count = observation.kind == KIND && observation.label == LABEL;
    let Some(Observed::Number(count)) = observation.value.as_ref().filter(|_| is_count) else {
        return None;
    };
    // A supplier may write a whole number as 3.0. The old language wrote it as 3.
    let written = count.as_f64()?;
    (written > 0.0).then(|| written.to_string())
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        assert_eq!(
            registration_problems(&BrokenInboundLinks),
            Vec::<String>::new()
        );
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        let manifest = BrokenInboundLinks.manifest();
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }
}
