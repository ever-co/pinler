// SPDX-License-Identifier: Apache-2.0
//! The import of an answer a person saw somewhere else and pasted, with the sources it named.
//!
//! It asks nobody and costs nothing. It stores the answer, says whether it names the brand, and lists its sources: whose
//! each one is, and which words of the answer it stands behind. A person who leaves the sources out says that the
//! answer showed none that could be copied, which is not the same as an answer without any.
//!
//! What an answer shows is read by `ever_pinler_supplier_evidence`, the same way as for the suppliers that ask a model
//! or a search engine, so an imported answer compares with a fetched one.

mod input;
mod provider;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Offer};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::settings::Field;
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_supplier_evidence::comparison_field;

pub use provider::AnswerImport;

/// The name saved runs, schedules and reports know it by.
pub const STORED_AS: &str = "answer-evidence";
/// Its one kind of research.
pub const ANSWERS: &str = "answers";

const NAME: &str = "Answer evidence import";

/// The plugin around [`AnswerImport`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ResearchAnswerEvidence;

fn fields() -> Vec<Field> {
    vec![
        Field::text(input::PROMPT.name, input::PROMPT.label).required(),
        Field::text(input::ENGINE.name, input::ENGINE.label).required(),
        Field::text(input::MODEL.name, input::MODEL.label).says_optional(),
        Field::textarea(input::ANSWER.name, input::ANSWER.label).required(),
        Field::textarea(input::CITATIONS.name, input::CITATIONS.label),
        Field::text(input::BRAND.name, input::BRAND.label).says_optional(),
        comparison_field(),
        Field::text(input::OBSERVED_AT.name, input::OBSERVED_AT.label).says_optional(),
    ]
}

#[async_trait]
impl Plugin for ResearchAnswerEvidence {
    fn manifest(&self) -> Manifest {
        let description = "Analyze a captured answer and its cited sources. Omit citations when the source did not \
                           expose them.";
        let answers = Offer::new(ANSWERS, description)
            .fields(fields())
            .sample_fields(&["answer", "citations", "observedAt"]);
        Manifest::plugin(
            PluginId::from_static("ever.research.answer-evidence"),
            NAME,
            "Reads an answer a person pasted: whether it names the brand, and which sources stand behind which words. \
             It needs no account.",
            Version::new(0, 1, 0),
        )
        .stored_as(STORED_AS)
        .offers::<dyn ResearchProvider>(vec![answers])
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn ResearchProvider>(|_| Ok(Arc::new(AnswerImport)));
    }
}
