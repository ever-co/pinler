// SPDX-License-Identifier: Apache-2.0
//! Every body the old server was asked about (`tests/golden/mentions/request-checks.json`): what it took is taken, and
//! what it refused is refused in one of its own sentences.

use std::collections::BTreeSet;
use std::pin::Pin;

use axum::extract::FromRequest as _;
use axum::http::Method;
use axum::response::IntoResponse as _;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiError, Body};
use serde::de::DeserializeOwned;
use serde_json::Value;
use utoipa::ToSchema;

use crate::domain::threads::timing::FollowUpSettings;

use super::super::{
    approval, follow_ups, pitches, prospects, questions, replies, sender, targeting, threads,
    tracking, writing,
};
use super::recorded::recording;
use super::{read, request};

/// The sentence a body is refused with, or none when it is taken.
type Asked = Pin<Box<dyn Future<Output = Option<String>>>>;

/// Asks one of the operations about a body.
type Ask = fn(String) -> Asked;

fn ask<T: DeserializeOwned + ToSchema + 'static>(text: String) -> Asked {
    ask_with(text, |_: &T| Ok(()))
}

/// The same for a body whose operation checks more than its description can say, before it looks for anything.
fn ask_with<T: DeserializeOwned + ToSchema + 'static>(
    text: String,
    check: fn(&T) -> Result<(), Problem>,
) -> Asked {
    Box::pin(async move {
        let asked = request(Method::POST, "/", Some(text));
        let refused = match Body::<T>::from_request(asked, &()).await {
            Ok(Body(input)) => ApiError::from(check(&input).err()?),
            Err(refused) => refused,
        };
        let (_, answer) = read(refused.into_response()).await;
        Some(answer["message"].as_str().unwrap_or_default().to_owned())
    })
}

/// The bodies of the old server by their names there.
const BODIES: [(&str, Ask); 20] = [
    ("BuyerQuestionsDto", ask::<questions::QuestionsInput>),
    ("SuggestBuyerQuestionsDto", ask::<questions::SuggestInput>),
    ("TrackBuyerQuestionsDto", ask::<tracking::TrackInput>),
    ("UpdateProspectDto", ask::<prospects::UpdateInput>),
    ("ImportProspectsDto", ask::<prospects::ImportInput>),
    ("OutreachTargetingDto", ask::<targeting::TargetingInput>),
    ("BlockDomainsDto", ask::<targeting::SitesInput>),
    ("OutreachSenderDto", ask::<sender::SenderInput>),
    ("PreparePitchDto", |text| {
        ask_with(text, pitches::PrepareInput::check)
    }),
    ("UpdatePitchDto", |text| {
        ask_with(text, pitches::UpdateInput::check)
    }),
    ("PitchDraftDto", ask::<pitches::DraftInput>),
    ("SkipPitchDto", ask::<pitches::SkipInput>),
    ("ApprovePitchDto", ask::<approval::ApproveInput>),
    ("ApprovePitchesDto", ask::<approval::ApproveSeveralInput>),
    ("PitchSentDto", ask::<approval::SentInput>),
    ("WritePitchDto", ask::<writing::WriteInput>),
    ("UpdateOutreachThreadDto", |text| {
        ask_with(text, threads::UpdateInput::check)
    }),
    ("OutreachReplyDto", |text| {
        ask_with(text, |reply: &replies::ReplyInput| reply.moment().map(drop))
    }),
    ("RedirectOutreachThreadDto", |text| {
        ask_with(text, follow_ups::RedirectInput::check)
    }),
    ("FollowUpSettingsDto", ask::<FollowUpSettings>),
];

/// The bodies the new server answers in other words on purpose: the body, what its note says, and why.
const OTHER_WORDS: [(&str, &str, &str); 7] = [
    (
        "OutreachTargetingDto",
        "languages",
        "The old sentence named one limit, by how many languages were sent, even when the language kept that limit.",
    ),
    (
        "UpdatePitchDto",
        "as null",
        "The old server took null for a member that has to stay, and answered 500 or put the website in place of the page.",
    ),
    (
        "PitchDraftDto",
        "a body that is no object",
        "The old sentences were about the members of a body that has none.",
    ),
    (
        "PitchDraftDto",
        "a number or text as it was written",
        "No pitch has a revision of more than 32 bits.",
    ),
    (
        "OutreachSenderDto",
        "a number or text as it was written",
        "Half a character is no text the database keeps, so the old server answered 500 later.",
    ),
    (
        "UpdateOutreachThreadDto",
        "state as null",
        "The old server took null for the state of a thread, and answered 500.",
    ),
    (
        "FollowUpSettingsDto",
        "a number or text as it was written",
        "A number no computer holds is refused with the whole body.",
    ),
];

/// The sentences of an old refusal. A member that broke several rules was refused with each of them.
fn sentences_of(output: &Value) -> Vec<&str> {
    match &output["refused"]["message"] {
        Value::Array(sentences) => sentences.iter().filter_map(Value::as_str).collect(),
        one => one.as_str().into_iter().collect(),
    }
}

/// What differs between the old answer about a body and the new one.
fn difference(output: &Value, said: Option<&str>) -> Option<String> {
    let old = sentences_of(output);
    match said {
        None if old.is_empty() => None,
        None => Some(format!("was refused with {old:?}, now it is taken")),
        Some(said) if old.is_empty() => Some(format!("was taken, now it is refused: {said}")),
        Some(said) if said.split(", ").any(|one| old.contains(&one)) || old.contains(&said) => None,
        Some(said) => Some(format!("was refused with {old:?}, now with {said}")),
    }
}

#[tokio::test]
async fn a_body_is_taken_or_refused_as_before() {
    let mut differences = Vec::new();
    let mut wanted = BTreeSet::new();
    let mut asked = 0;
    for case in recording("request-checks.json") {
        let name = case["input"][0].as_str().expect("the name of the body");
        let body = case["input"][1].as_str().expect("the body as it was sent");
        let Some((_, ask)) = BODIES.iter().find(|(one, _)| *one == name) else {
            continue;
        };
        asked += 1;
        let said = ask(body.to_owned()).await;
        if let Some(difference) = difference(&case["output"], said.as_deref()) {
            let note = case["note"].as_str().unwrap_or_default();
            let is_wanted =
                |(body, part, _): &&(&str, &str, &str)| *body == name && note.contains(part);
            if let Some((.., why)) = OTHER_WORDS.iter().find(is_wanted) {
                wanted.insert(*why);
                continue;
            }
            let shown: String = body.chars().take(90).collect();
            differences.push(format!("{name}, {}: {shown} {difference}", case["note"]));
        }
    }
    assert!(asked > 600, "only {asked} bodies were asked about");
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(wanted.len(), OTHER_WORDS.len(), "{wanted:?}");
}
