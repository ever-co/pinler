// SPDX-License-Identifier: Apache-2.0
//! The judge on a model: it asks a model the workspace connected to rule on each company an answer may name.
//!
//! One request goes out per answer. It holds the answer, its language and, for each company with candidates, its id,
//! names, domains, description and numbered passages. The model replies with the one object of a schema: per company a
//! state, whether it is recommended, a tone or none, two confidences and the number of the passage that holds the
//! evidence. It never quotes, so a verdict points at a passage that exists, or the reply is not used.
//!
//! An answer longer than [`LONGEST_ANSWER`] characters goes out as its passages alone, and more than [`MOST_COMPANIES`]
//! companies go out in groups. A reply that breaks a rule, or that the model refused to write, is asked once more in two
//! halves of its companies; a half whose reply breaks a rule again stays unjudged, to be asked later. Any other error of
//! the model reaches the caller, which tries again when it says so. The temperature is 0 and the model is pinned.
//!
//! The version of the judge is a hash of the instructions, the schema, the limits, the model and the version of
//! `answer-text`, so a change of any of them rules on stored answers again. The calls are the module's to count:
//! [`ModelJudge::rule`] gives the tokens of each one beside the verdicts. Without a model, the judge by name alone
//! rules ([`by_name_only`]), and its verdicts say so.

mod ask;
pub mod kept;
mod reply;
pub mod score;
pub mod set;

use ever_pinler_answer_text::passages;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_model_api::{ModelClient, ModelError};
use ever_pinler_stable_json::sha256;
use ever_pinler_visibility_judge_api::{
    JudgeRequest, JudgeVersion, Judged, JudgedCompany, MentionState, Verdict, VisibilityJudge,
};
use serde_json::json;

pub use ask::{LONGEST_ANSWER, MOST_COMPANIES};

/// The characters of the hash in a version.
const HASH_LENGTH: usize = 16;

/// The version of the judge by name alone. It changes when the way it rules changes.
pub const NAMES_VERSION: &str = "names-1";

/// The verdicts by name alone, for a workspace without a model: every company with a candidate counts as named, on its
/// first candidate, with no tone and nothing recommended, and the verdicts say so. The screens show "by name only" beside
/// every figure that rests on them.
#[must_use]
pub fn by_name_only(request: &JudgeRequest) -> Judged {
    let verdicts = request.companies.iter().filter_map(|company| {
        let first = company
            .candidates
            .iter()
            .min_by_key(|candidate| candidate.start)?;
        Some(Verdict {
            company: company.id.clone(),
            state: MentionState::Named,
            recommended: false,
            tone: None,
            state_confidence: 1.0,
            tone_confidence: None,
            passage: first.number,
        })
    });
    Judged {
        verdicts: verdicts.collect(),
        version: NAMES_VERSION.to_owned(),
        by_name_only: true,
        unjudged: Vec::new(),
    }
}

/// The model a judge asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pinned {
    /// The plugin that connects the model.
    pub part: String,
    /// The model of that plugin. Without it, the model of its settings.
    pub model: Option<String>,
}

/// One call of the model, for the ledger of the module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// The companies it asked about.
    pub companies: usize,
    /// The model the service says answered.
    pub answered_by: Option<String>,
    /// The tokens of the request, where the service says.
    pub input_tokens: Option<u64>,
    /// The tokens of the reply, where the service says.
    pub output_tokens: Option<u64>,
    /// Whether its verdicts were used.
    pub usable: bool,
}

/// The verdicts on one answer and the calls they took.
#[derive(Debug, Clone, PartialEq)]
pub struct Ruling {
    /// The verdicts, in the order of the companies asked, and the companies left unjudged.
    pub judged: Judged,
    /// Each call of the model, in order.
    pub asked: Vec<Asked>,
}

/// The version of the judge on this model.
#[must_use]
pub fn version_of(pinned: &Pinned) -> String {
    let basis = json!({
        "instructions": ask::INSTRUCTIONS,
        "schema": ask::schema(),
        "longestAnswer": LONGEST_ANSWER,
        "mostCompanies": MOST_COMPANIES,
        "part": pinned.part,
        "model": pinned.model,
        "answerText": passages::VERSION,
    });
    let hash = sha256(&basis);
    let short = hash.get(..HASH_LENGTH).unwrap_or(&hash);
    format!("model-{short}")
}

/// The judge on one model.
#[derive(Debug, Clone)]
pub struct ModelJudge {
    client: ModelClient,
    pinned: Pinned,
    version: String,
}

/// Whether the model gave no reply worth reading for this request, so that it is asked again in halves.
fn is_unreadable(error: &CallError) -> bool {
    matches!(
        ModelError::of(error),
        Some(ModelError::Refused | ModelError::InvalidAnswer)
    )
}

impl ModelJudge {
    /// The judge on the model of a client.
    #[must_use]
    pub fn new(client: ModelClient, pinned: Pinned) -> Self {
        let version = version_of(&pinned);
        Self {
            client,
            pinned,
            version,
        }
    }

    /// Its version.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The verdicts on an answer, and every call of the model they took.
    pub async fn rule(&self, call: &Call, request: &JudgeRequest) -> Answer<Ruling> {
        let asking: Vec<&JudgedCompany> = request
            .companies
            .iter()
            .filter(|company| !company.candidates.is_empty())
            .collect();
        let mut ruling = Ruling {
            judged: Judged {
                verdicts: Vec::new(),
                version: self.version.clone(),
                by_name_only: false,
                unjudged: Vec::new(),
            },
            asked: Vec::new(),
        };
        for group in asking.chunks(MOST_COMPANIES) {
            self.rule_group(call, request, group, &mut ruling).await?;
        }
        let place = |verdict: &Verdict| {
            asking
                .iter()
                .position(|company| company.id == verdict.company)
        };
        ruling.judged.verdicts.sort_by_key(|verdict| place(verdict));
        Ok(ruling)
    }

    /// One group, and its two halves once more when its reply breaks a rule.
    async fn rule_group(
        &self,
        call: &Call,
        request: &JudgeRequest,
        group: &[&JudgedCompany],
        ruling: &mut Ruling,
    ) -> Answer<()> {
        if let Some(verdicts) = self.ask(call, request, group, ruling).await? {
            ruling.judged.verdicts.extend(verdicts);
            return Ok(());
        }
        let (first, second) = group.split_at(group.len().div_ceil(2));
        for half in [first, second].into_iter().filter(|half| !half.is_empty()) {
            match self.ask(call, request, half, ruling).await? {
                Some(verdicts) => ruling.judged.verdicts.extend(verdicts),
                None => ruling
                    .judged
                    .unjudged
                    .extend(half.iter().map(|company| company.id.clone())),
            }
        }
        Ok(())
    }

    /// One call of the model: the verdicts when its reply keeps every rule.
    async fn ask(
        &self,
        call: &Call,
        request: &JudgeRequest,
        group: &[&JudgedCompany],
        ruling: &mut Ruling,
    ) -> Answer<Option<Vec<Verdict>>> {
        let question = ask::question(&self.pinned, request, group);
        let reply = match self.client.complete(call, question).await {
            Ok(reply) => reply,
            Err(error) if is_unreadable(&error) => {
                ruling.asked.push(Asked {
                    companies: group.len(),
                    answered_by: None,
                    input_tokens: None,
                    output_tokens: None,
                    usable: false,
                });
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let verdicts = reply::verdicts(group, &reply);
        ruling.asked.push(Asked {
            companies: group.len(),
            answered_by: reply.model,
            input_tokens: reply.input_tokens,
            output_tokens: reply.output_tokens,
            usable: verdicts.is_some(),
        });
        Ok(verdicts)
    }
}

#[async_trait]
impl VisibilityJudge for ModelJudge {
    async fn judge(&self, call: &Call, request: JudgeRequest) -> Answer<Judged> {
        Ok(self.rule(call, &request).await?.judged)
    }

    async fn version(&self, _: &Call, _: Nothing) -> Answer<JudgeVersion> {
        Ok(JudgeVersion {
            version: self.version.clone(),
            by_name_only: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pinned(model: Option<&str>) -> Pinned {
        Pinned {
            part: "ever.model.made-up".to_owned(),
            model: model.map(str::to_owned),
        }
    }

    #[test]
    fn the_version_follows_the_model_and_stays_for_the_same_one() {
        let first = version_of(&pinned(Some("made-up-model-1")));
        assert_eq!(first, version_of(&pinned(Some("made-up-model-1"))));
        assert_ne!(first, version_of(&pinned(Some("made-up-model-2"))));
        assert_ne!(first, version_of(&pinned(None)));
        assert!(first.starts_with("model-"), "{first}");
        assert_eq!(first.len(), "model-".len() + HASH_LENGTH);
    }

    #[test]
    fn the_schema_refuses_other_members_in_every_object() {
        fn objects(value: &serde_json::Value, found: &mut Vec<serde_json::Value>) {
            if let Some(members) = value.as_object() {
                if members.get("type") == Some(&json!("object")) {
                    found.push(value.clone());
                }
                members.values().for_each(|one| objects(one, found));
            }
        }
        let mut found = Vec::new();
        objects(&ask::schema(), &mut found);
        assert_eq!(found.len(), 2);
        for object in found {
            assert_eq!(object["additionalProperties"], json!(false));
        }
    }
}
