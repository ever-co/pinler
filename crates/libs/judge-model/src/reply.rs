// SPDX-License-Identifier: Apache-2.0
//! What the model replied, as verdicts that keep every rule, or nothing.

use ever_pinler_model_api::{ChatReply, Stop};
use ever_pinler_visibility_judge_api::{
    JudgeRequest, Judged, JudgedCompany, Verdict, verdict_problems,
};
use serde::Deserialize;

/// The one object the schema describes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    verdicts: Vec<Verdict>,
}

/// The text of the reply without a code fence around it, which some models add even when a schema is set.
fn unfenced(text: &str) -> &str {
    let trimmed = text.trim();
    let Some(inside) = trimmed
        .strip_prefix("```")
        .and_then(|rest| rest.strip_suffix("```"))
    else {
        return trimmed;
    };
    let inside = inside.strip_prefix("json").unwrap_or(inside);
    inside.trim()
}

/// The verdicts on the companies of the group, in their order, when the reply is the object of the schema and every
/// verdict keeps the rules of the contract: one per company asked, on a passage of that company, confidences from 0 to
/// 1, no tone or recommendation for a company that is not named. Anything else is a reply to ask again.
pub(crate) fn verdicts(group: &[&JudgedCompany], reply: &ChatReply) -> Option<Vec<Verdict>> {
    if matches!(reply.stop, Stop::TokenLimit | Stop::ToolCalls) {
        return None;
    }
    let read: Reply = serde_json::from_str(unfenced(&reply.text)).ok()?;
    let asked = JudgeRequest {
        answer: String::new(),
        language: None,
        companies: group.iter().map(|one| (*one).clone()).collect(),
    };
    let judged = Judged {
        verdicts: read.verdicts,
        version: "checked".to_owned(),
        by_name_only: false,
        unjudged: Vec::new(),
    };
    if !verdict_problems(&asked, &judged).is_empty() {
        return None;
    }
    let mut verdicts = judged.verdicts;
    let place = |verdict: &Verdict| {
        group
            .iter()
            .position(|company| company.id == verdict.company)
    };
    verdicts.sort_by_key(|verdict| place(verdict));
    Some(verdicts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fence_around_the_object_is_taken_off() {
        assert_eq!(
            unfenced("```json\n{\"verdicts\": []}\n```"),
            "{\"verdicts\": []}"
        );
        assert_eq!(unfenced("  {\"verdicts\": []} "), "{\"verdicts\": []}");
        assert_eq!(unfenced("```{}```"), "{}");
    }
}
