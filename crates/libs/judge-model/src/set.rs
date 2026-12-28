// SPDX-License-Identifier: Apache-2.0
//! The labelled set of the judge: answers written for it, with a label for each company they track, and the request
//! a judge reads for each answer.

use std::collections::BTreeMap;

use ever_pinler_answer_text::passages::{Tracked, candidates};
use ever_pinler_visibility_judge_api::{Candidate, JudgeRequest, JudgedCompany, Tone};
use serde::{Deserialize, Serialize};

/// The set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Set {
    /// Its version, which a report names.
    pub version: String,
    /// What it is.
    pub about: String,
    /// The made-up companies its labels name, by key.
    pub companies: BTreeMap<String, SetCompany>,
    /// The answers.
    pub answers: Vec<Case>,
}

/// A made-up company of the set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetCompany {
    /// Its names.
    pub names: Vec<String>,
    /// Its domains.
    pub domains: Vec<String>,
    /// What it does.
    pub description: String,
}

/// Whether an answer tunes the judge or only measures it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// Read while the judge is tuned.
    Tune,
    /// Never read while the judge is tuned: the targets hold on these.
    HeldOut,
}

/// One answer of the set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// Its key, such as `plain-001`.
    pub id: String,
    /// The kind of case, such as `same_name`.
    pub kind: String,
    /// The language of the answer.
    pub language: String,
    /// Its part.
    pub part: Part,
    /// The answer as an engine would give it.
    pub text: String,
    /// One label for each company the answer is read for.
    pub labels: Vec<Label>,
}

/// What a reader decided about a company in an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelState {
    /// The answer speaks of the company.
    Named,
    /// The name stands for something else.
    OtherMeaning,
    /// The name stands for another company.
    OtherCompany,
    /// The answer says it knows nothing of the company, or declines to speak of it.
    KnowsNothing,
    /// The answer does not name the company.
    NotNamed,
}

/// The label of one company in one answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Label {
    /// The key of the company.
    pub company: String,
    /// What the answer does with it.
    pub state: LabelState,
    /// Whether the answer recommends it.
    pub recommended: bool,
    /// The tone towards it, for a company the answer speaks of.
    pub tone: Option<Tone>,
    /// The words of the answer the label rests on.
    pub evidence: Option<String>,
}

impl Set {
    /// Reads a set.
    ///
    /// # Errors
    ///
    /// The text is not a set.
    pub fn read(text: &str) -> serde_json::Result<Self> {
        serde_json::from_str(text)
    }

    /// The request of an answer, as the module would send it: the companies it labels that the answer names, each
    /// with its passages, numbered from 1 through the request.
    #[must_use]
    pub fn request(&self, case: &Case) -> JudgeRequest {
        let known: Vec<(&String, &SetCompany)> = case
            .labels
            .iter()
            .filter_map(|label| self.companies.get_key_value(&label.company))
            .collect();
        let tracked: Vec<Tracked<'_>> = known
            .iter()
            .map(|(_, company)| Tracked {
                names: &company.names,
                domains: &company.domains,
            })
            .collect();
        let mut number = 0;
        let mut companies = Vec::new();
        for ((key, company), held) in known.iter().zip(candidates(&case.text, &tracked)) {
            if held.passages.is_empty() {
                continue;
            }
            let mut listed = Vec::new();
            for passage in held.passages {
                number += 1;
                listed.push(Candidate {
                    number,
                    start: place(passage.span.start),
                    end: place(passage.span.end),
                    text: passage.text,
                });
            }
            companies.push(JudgedCompany {
                id: (*key).clone(),
                names: company.names.clone(),
                domains: company.domains.clone(),
                description: company.description.clone(),
                candidates: listed,
            });
        }
        JudgeRequest {
            answer: case.text.clone(),
            language: Some(case.language.clone()),
            companies,
        }
    }
}

/// A place as a candidate gives it.
fn place(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}
