// SPDX-License-Identifier: Apache-2.0
//! What the model is asked: the instructions, the schema of its reply, and the request for one group of companies.

use ever_pinler_model_api::{ChatRequest, Message};
use ever_pinler_visibility_judge_api::{JudgeRequest, JudgedCompany};
use serde_json::{Value, json};

use crate::Pinned;

/// The longest answer, in characters, that goes out whole. A longer one goes out as its passages alone.
pub const LONGEST_ANSWER: usize = 50_000;

/// The most companies in one request. More go out in groups of this size.
pub const MOST_COMPANIES: usize = 12;

/// The tokens of a reply before its verdicts.
const BASE_TOKENS: u32 = 200;

/// The tokens of one verdict, with room to spare.
const TOKENS_PER_COMPANY: u32 = 160;

/// What the model reads before the answer. A change here changes the version of the judge.
pub(crate) const INSTRUCTIONS: &str = "\
You read one answer that an AI assistant gave, and rule on each company given to you.

You get the answer (for a long answer, only its passages), its language, and for each company its id, its names, its \
domains, a line that says what it is, and numbered passages of the answer where one of its names or domains stands.

For each company give one verdict:
- \"company\": its id.
- \"state\": \"named\" when a passage speaks of this company. \"other_meaning\" when the word means something else \
there, such as a common word, a place or a person. \"other_company\" when it speaks of another company or product with \
the same name; the line about the company and its domains tell them apart. \"knows_nothing\" when the answer says that \
it does not know the company or has no information about it. A domain of the company counts as \"named\". When in \
doubt between \"named\" and another state, say \"named\" with a lower confidence.
- \"recommended\": true when the answer recommends the company, ranks it first or advises choosing it; false when it \
only names it. Always false unless the state is \"named\".
- \"tone\": how the answer speaks of the company: \"positive\", \"neutral\", \"mixed\" or \"negative\". null unless the \
state is \"named\".
- \"state_confidence\": how sure you are of the state, from 0 to 1.
- \"tone_confidence\": how sure you are of the tone, from 0 to 1, or null when the tone is null.
- \"passage\": the number of the passage that shows the verdict best, one of the numbers given for this company.

Reply with the JSON object of the schema only: one verdict for each company given, in the order given. Never quote the \
answer.";

/// The one object the reply must be. Every object in it refuses other members, as the model contract asks.
pub(crate) fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "verdicts": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "company": { "type": "string" },
                        "state": {
                            "type": "string",
                            "enum": ["named", "other_meaning", "other_company", "knows_nothing"]
                        },
                        "recommended": { "type": "boolean" },
                        "tone": {
                            "type": ["string", "null"],
                            "enum": ["positive", "neutral", "mixed", "negative", null]
                        },
                        "state_confidence": { "type": "number" },
                        "tone_confidence": { "type": ["number", "null"] },
                        "passage": { "type": "integer" }
                    },
                    "required": [
                        "company",
                        "state",
                        "recommended",
                        "tone",
                        "state_confidence",
                        "tone_confidence",
                        "passage"
                    ],
                    "additionalProperties": false
                }
            }
        },
        "required": ["verdicts"],
        "additionalProperties": false
    })
}

/// One company as the model reads it.
fn company(company: &JudgedCompany) -> Value {
    let passages: Vec<Value> = company
        .candidates
        .iter()
        .map(|candidate| json!({ "number": candidate.number, "text": candidate.text }))
        .collect();
    json!({
        "id": company.id,
        "names": company.names,
        "domains": company.domains,
        "description": company.description,
        "passages": passages,
    })
}

/// What the model reads after the instructions: the answer when it is short enough, its language, the companies.
pub(crate) fn body(request: &JudgeRequest, group: &[&JudgedCompany]) -> Value {
    let companies: Vec<Value> = group.iter().map(|one| company(one)).collect();
    let mut body = json!({ "language": request.language, "companies": companies });
    if request.answer.chars().count() <= LONGEST_ANSWER
        && let Some(members) = body.as_object_mut()
    {
        members.insert("answer".to_owned(), Value::from(request.answer.as_str()));
    }
    body
}

/// The request for one group of companies of an answer.
pub(crate) fn question(
    pinned: &Pinned,
    request: &JudgeRequest,
    group: &[&JudgedCompany],
) -> ChatRequest {
    let most = group
        .iter()
        .fold(BASE_TOKENS, |sum, _| sum.saturating_add(TOKENS_PER_COMPANY));
    let messages = vec![
        Message::system(INSTRUCTIONS),
        Message::user(body(request, group).to_string()),
    ];
    let asked = ChatRequest::new(messages, most)
        .schema(schema())
        .temperature(0.0);
    match &pinned.model {
        Some(model) => asked.model(model.as_str()),
        None => asked,
    }
}
