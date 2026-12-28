// SPDX-License-Identifier: Apache-2.0
//! A number a module can count for a campaign, so that it can be its goal.

use ever_pinler_attribution_api::Measure;
use ever_pinler_core::contract::ContractRef;
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::part::CampaignId;

/// The longest words of a figure, in characters.
const WORDS_LENGTH: usize = 60;

/// The longest sentence about a figure, in characters.
const SENTENCE_LENGTH: usize = 240;

/// What a figure counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FigureUnit {
    /// People, each once.
    People,
    /// Things: places, articles, links.
    Things,
}

/// A number a module counts: `campaigns.figure@1`. The module answers with a [`Measure`], which is a number with its source
/// or the reason why there is none. It never answers 0 for something nobody counted.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct CampaignFigure {
    /// Its name, which begins with the id of the module, such as `submissions.listed`.
    pub name: DeclName,
    /// What is counted, as it stands behind a number: "places that list you".
    pub words: String,
    /// People or things.
    pub unit: FigureUnit,
    /// How it is counted, in a sentence, and what it does not say.
    pub sentence: String,
    /// The kinds of row it can count for one by one. Empty: only for the project as a whole.
    #[serde(default)]
    pub rows: Vec<DeclName>,
}

impl Declaration for CampaignFigure {
    const DECLARATION: ContractRef = ContractRef::from_static("campaigns.figure", 1);
    type Asked = ReadFigure;
    type Answer = Measure;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for (what, text, most) in [
            ("its words", &self.words, WORDS_LENGTH),
            ("its sentence", &self.sentence, SENTENCE_LENGTH),
        ] {
            if text.trim().is_empty() || text.chars().count() > most {
                problems.push(format!("{what} need 1 to {most} characters"));
            }
        }
        problems
    }
}

/// The question for a number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadFigure {
    /// The project.
    pub project: ProjectId,
    /// The campaign.
    pub campaign: CampaignId,
    /// The record of one row. Left out: for the campaign as a whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<RecordRef>,
    /// From when on it counts.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub from: OffsetDateTime,
    /// Until when.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub until: OffsetDateTime,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_needs_words_and_a_sentence() {
        let listed = CampaignFigure {
            name: DeclName::from_static("submissions.listed"),
            words: "places that list you".to_owned(),
            unit: FigureUnit::Things,
            sentence: "Checked by Pinler on the page of each place.".to_owned(),
            rows: vec![DeclName::from_static("submissions.plan")],
        };
        assert_eq!(listed.problems(), Vec::<String>::new());
        let silent = CampaignFigure {
            words: String::new(),
            ..listed
        };
        assert_eq!(silent.problems(), ["its words need 1 to 60 characters"]);
    }
}
