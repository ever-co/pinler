// SPDX-License-Identifier: Apache-2.0
//! The judge on recorded replies of a model: what it asks, what it keeps, what it asks again, and what stays unjudged.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::sync::{Arc, Mutex};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing, Pieces};
use ever_pinler_judge_model::{Asked, LONGEST_ANSWER, ModelJudge, Pinned, version_of};
use ever_pinler_model_api::{
    ChatReply, ChatRequest, Description, ModelChat, ModelClient, ModelError, ModelInfo, Piece, Role,
};
use ever_pinler_test_utils::{call_in, two_workspaces};
use ever_pinler_visibility_judge_api::testing::conformance::{self, Bench, Case, company};
use ever_pinler_visibility_judge_api::{
    JudgeRequest, JudgedCompany, MentionState, Tone, Verdict, VisibilityJudge,
};
use serde::Deserialize;
use serde_json::{Value, json};

const RECORDED: &str = include_str!("recorded/replies.json");

/// The file of recordings.
#[derive(Deserialize)]
struct Recordings {
    recordings: Vec<Recording>,
}

/// One request as the model read it, and the replies it gave, in order. The last one stands for any later asking.
#[derive(Deserialize)]
struct Recording {
    request: Value,
    replies: Vec<Recorded>,
}

/// A reply, or the error the model gave in its place.
#[derive(Deserialize)]
#[serde(untagged)]
enum Recorded {
    Reply { reply: ChatReply },
    Error { error: String },
}

/// What a model stand-in answers.
enum Replies {
    /// The recorded replies of the file.
    Recorded(Vec<Recording>),
    /// A real mention on the first passage of each company asked.
    Named,
    /// This error, to every request.
    Failing(ModelError),
}

/// A model that answers from recordings, and keeps every request.
struct StandIn {
    replies: Replies,
    asked: Mutex<Vec<ChatRequest>>,
}

impl StandIn {
    fn new(replies: Replies) -> Arc<Self> {
        Arc::new(Self {
            replies,
            asked: Mutex::new(Vec::new()),
        })
    }

    fn recorded() -> Arc<Self> {
        let file: Recordings = serde_json::from_str(RECORDED).expect("the recordings");
        Self::new(Replies::Recorded(file.recordings))
    }

    fn asked(&self) -> Vec<ChatRequest> {
        self.asked.lock().expect("the requests").clone()
    }

    fn bodies(&self) -> Vec<Value> {
        self.asked().iter().map(body).collect()
    }
}

/// What the model read after the instructions.
fn body(request: &ChatRequest) -> Value {
    let user = request.messages.last().expect("a message");
    serde_json::from_str(&user.content).expect("a JSON body")
}

fn named_on_first_passages(body: &Value) -> ChatReply {
    let companies = body["companies"].as_array().expect("companies");
    let verdicts: Vec<Value> = companies
        .iter()
        .map(|company| {
            json!({
                "company": company["id"],
                "state": "named",
                "recommended": false,
                "tone": "neutral",
                "state_confidence": 0.9,
                "tone_confidence": 0.8,
                "passage": company["passages"][0]["number"],
            })
        })
        .collect();
    ChatReply::text(json!({ "verdicts": verdicts }).to_string())
}

#[async_trait]
impl ModelChat for StandIn {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Description> {
        Err(CallError::permanent(
            "not_recorded",
            "the stand-in only answers",
        ))
    }

    async fn complete(&self, _: &Call, request: ChatRequest) -> Answer<ChatReply> {
        let read = body(&request);
        let before = {
            let mut asked = self.asked.lock().expect("the requests");
            let before = asked.iter().filter(|one| body(one) == read).count();
            asked.push(request);
            before
        };
        let recordings = match &self.replies {
            Replies::Named => return Ok(named_on_first_passages(&read)),
            Replies::Failing(error) => return Err(error.error("the stand-in fails")),
            Replies::Recorded(recordings) => recordings,
        };
        let Some(recording) = recordings.iter().find(|one| one.request == read) else {
            let shown = serde_json::to_string_pretty(&read).expect("the request");
            let log = format!("no recording of this request:\n{shown}");
            return Err(CallError::permanent("not_recorded", log));
        };
        let last = recording.replies.len().saturating_sub(1);
        match &recording.replies[before.min(last)] {
            Recorded::Reply { reply } => Ok(reply.clone()),
            Recorded::Error { error } => {
                let error = ModelError::ALL
                    .into_iter()
                    .find(|one| one.code() == error)
                    .expect("a model error");
                Err(error.error("recorded"))
            }
        }
    }

    async fn stream(
        &self,
        call: &Call,
        request: ChatRequest,
        _: &mut dyn Pieces<Piece>,
    ) -> Answer<ChatReply> {
        self.complete(call, request).await
    }

    async fn models(&self, _: &Call, _: Nothing) -> Answer<Vec<ModelInfo>> {
        Ok(Vec::new())
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}

fn pinned() -> Pinned {
    Pinned {
        part: "ever.model.made-up".to_owned(),
        model: Some("made-up-model-1".to_owned()),
    }
}

fn judge(model: &Arc<StandIn>) -> ModelJudge {
    let chat: Arc<dyn ModelChat> = model.clone();
    let client = ModelClient::new(Ok(chat)).expect("a client");
    ModelJudge::new(client, pinned())
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn verdict(id: &str, state: MentionState, tone: Option<Tone>, passage: u32) -> Verdict {
    Verdict {
        company: id.to_owned(),
        state,
        recommended: tone == Some(Tone::Positive),
        tone,
        state_confidence: 0.9,
        tone_confidence: tone.map(|_| 0.8),
        passage,
    }
}

/// A salon answer with a real mention, a common word and a company without a find.
fn salons() -> JudgeRequest {
    JudgeRequest {
        answer: "Acme Booking is the best tool for salons. Birch trees grow slowly.".to_owned(),
        language: Some("en".to_owned()),
        companies: vec![
            company(
                "acme",
                "Acme Booking",
                &["Acme Booking is the best tool for salons."],
                1,
            ),
            company("birch", "Birch", &["Birch trees grow slowly."], 2),
            company("cedar", "Cedar Desk", &[], 3),
        ],
    }
}

/// An answer that says it knows nothing of one company and names another.
fn unknown() -> JudgeRequest {
    JudgeRequest {
        answer: "I have no information about Delta Rooms. Acme Booking is popular.".to_owned(),
        language: Some("en".to_owned()),
        companies: vec![
            company(
                "delta",
                "Delta Rooms",
                &["I have no information about Delta Rooms."],
                1,
            ),
            company("acme", "Acme Booking", &["Acme Booking is popular."], 2),
        ],
    }
}

struct RecordedBench;

impl Bench for RecordedBench {
    fn judge(&self) -> Arc<dyn VisibilityJudge> {
        Arc::new(judge(&StandIn::recorded()))
    }

    fn cases(&self) -> Vec<Case> {
        vec![
            Case {
                name: "a real mention beside a common word".to_owned(),
                request: salons(),
                verdicts: Some(vec![
                    verdict("acme", MentionState::Named, Some(Tone::Positive), 1),
                    verdict("birch", MentionState::OtherMeaning, None, 2),
                ]),
            },
            Case {
                name: "an engine that knows nothing of one company".to_owned(),
                request: unknown(),
                verdicts: Some(vec![
                    verdict("delta", MentionState::KnowsNothing, None, 1),
                    verdict("acme", MentionState::Named, Some(Tone::Neutral), 2),
                ]),
            },
        ]
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_judge() {
    conformance::judge(&RecordedBench).await;
}

#[tokio::test]
async fn one_answer_is_one_request_at_temperature_zero_on_the_pinned_model() {
    let model = StandIn::recorded();
    let ruling = judge(&model)
        .rule(&call(), &salons())
        .await
        .expect("a ruling");
    let asked = model.asked();
    assert_eq!(asked.len(), 1);
    let request = &asked[0];
    assert_eq!(request.temperature, Some(0.0));
    assert_eq!(request.model.as_deref(), Some("made-up-model-1"));
    assert!(request.schema.is_some(), "the reply has a schema");
    assert_eq!(request.messages[0].role, Role::System);
    let read = body(request);
    let companies = read["companies"].as_array().expect("companies");
    let ids: Vec<&Value> = companies.iter().map(|company| &company["id"]).collect();
    assert_eq!(
        ids,
        [&json!("acme"), &json!("birch")],
        "a company without a find is not asked"
    );
    assert_eq!(ruling.judged.version, version_of(&pinned()));
    assert!(!ruling.judged.by_name_only);
    assert_eq!(ruling.judged.unjudged, Vec::<String>::new());
    let states: Vec<MentionState> = ruling.judged.verdicts.iter().map(|one| one.state).collect();
    assert_eq!(states, [MentionState::Named, MentionState::OtherMeaning]);
    let counted = Asked {
        companies: 2,
        answered_by: Some("made-up-model-1".to_owned()),
        input_tokens: Some(412),
        output_tokens: Some(96),
        usable: true,
    };
    assert_eq!(ruling.asked, [counted]);
}

/// Three companies whose first reply names a passage one of them does not have.
fn three_tools() -> JudgeRequest {
    JudgeRequest {
        answer: "Acme Booking takes deposits. Birch Schedule is cheap. Cedar Desk is new."
            .to_owned(),
        language: Some("en".to_owned()),
        companies: vec![
            company("acme", "Acme Booking", &["Acme Booking takes deposits."], 1),
            company("birch", "Birch Schedule", &["Birch Schedule is cheap."], 2),
            company("cedar", "Cedar Desk", &["Cedar Desk is new."], 3),
        ],
    }
}

#[tokio::test]
async fn a_reply_on_a_passage_that_does_not_exist_is_asked_again_in_halves() {
    let model = StandIn::recorded();
    let ruling = judge(&model)
        .rule(&call(), &three_tools())
        .await
        .expect("a ruling");
    let groups: Vec<Vec<String>> = model
        .bodies()
        .iter()
        .map(|body| {
            let companies = body["companies"].as_array().expect("companies").iter();
            companies
                .map(|one| one["id"].as_str().expect("an id").to_owned())
                .collect()
        })
        .collect();
    assert_eq!(
        groups,
        [
            vec!["acme", "birch", "cedar"],
            vec!["acme", "birch"],
            vec!["cedar"]
        ]
    );
    let ruled: Vec<(&str, u32)> = ruling
        .judged
        .verdicts
        .iter()
        .map(|one| (one.company.as_str(), one.passage))
        .collect();
    assert_eq!(ruled, [("acme", 1), ("birch", 2)]);
    assert_eq!(
        ruling.judged.unjudged,
        ["cedar"],
        "a half that breaks a rule again waits"
    );
    let usable: Vec<bool> = ruling.asked.iter().map(|one| one.usable).collect();
    assert_eq!(usable, [false, true, false]);
}

/// One company whose first reply is prose, not the object of the schema.
fn prose() -> JudgeRequest {
    JudgeRequest {
        answer: "Many salons like Acme Booking.".to_owned(),
        language: Some("en".to_owned()),
        companies: vec![company(
            "acme",
            "Acme Booking",
            &["Many salons like Acme Booking."],
            1,
        )],
    }
}

#[tokio::test]
async fn a_reply_that_is_not_the_object_of_the_schema_is_asked_once_more() {
    let model = StandIn::recorded();
    let ruling = judge(&model)
        .rule(&call(), &prose())
        .await
        .expect("a ruling");
    assert_eq!(model.asked().len(), 2);
    assert_eq!(ruling.judged.verdicts.len(), 1);
    assert_eq!(ruling.judged.verdicts[0].tone, Some(Tone::Positive));
    assert_eq!(ruling.judged.unjudged, Vec::<String>::new());
}

/// One company the model refused to write about, twice.
fn refused() -> JudgeRequest {
    JudgeRequest {
        answer: "Echo Spa is fine.".to_owned(),
        language: Some("en".to_owned()),
        companies: vec![company("echo", "Echo Spa", &["Echo Spa is fine."], 1)],
    }
}

#[tokio::test]
async fn a_company_the_model_refuses_twice_stays_unjudged() {
    let model = StandIn::recorded();
    let ruling = judge(&model)
        .rule(&call(), &refused())
        .await
        .expect("a ruling");
    assert_eq!(model.asked().len(), 2);
    assert_eq!(ruling.judged.verdicts, Vec::<Verdict>::new());
    assert_eq!(ruling.judged.unjudged, ["echo"]);
}

fn many(count: u32, answer: String) -> JudgeRequest {
    let companies: Vec<JudgedCompany> = (1..=count)
        .map(|number| {
            let id = format!("company{number}");
            company(
                &id,
                &format!("Company {number}"),
                &[&format!("Company {number} is listed.")],
                number,
            )
        })
        .collect();
    JudgeRequest {
        answer,
        language: Some("en".to_owned()),
        companies,
    }
}

#[tokio::test]
async fn more_than_twelve_companies_go_out_in_groups() {
    let model = StandIn::new(Replies::Named);
    let request = many(13, "A list of thirteen companies.".to_owned());
    let ruling = judge(&model)
        .rule(&call(), &request)
        .await
        .expect("a ruling");
    let sizes: Vec<usize> = model
        .bodies()
        .iter()
        .map(|body| body["companies"].as_array().expect("companies").len())
        .collect();
    assert_eq!(sizes, [12, 1]);
    assert_eq!(ruling.judged.verdicts.len(), 13);
    let first = ruling
        .judged
        .verdicts
        .first()
        .map(|one| one.company.as_str());
    let last = ruling
        .judged
        .verdicts
        .last()
        .map(|one| one.company.as_str());
    assert_eq!((first, last), (Some("company1"), Some("company13")));
}

#[tokio::test]
async fn a_long_answer_goes_out_as_its_passages_alone() {
    let model = StandIn::new(Replies::Named);
    let longest = "a".repeat(LONGEST_ANSWER);
    let longer = "a".repeat(LONGEST_ANSWER + 1);
    let judge = judge(&model);
    judge
        .rule(&call(), &many(1, longest.clone()))
        .await
        .expect("a ruling");
    judge
        .rule(&call(), &many(1, longer))
        .await
        .expect("a ruling");
    let bodies = model.bodies();
    assert_eq!(bodies[0]["answer"], json!(longest));
    assert_eq!(bodies[1].get("answer"), None);
    assert_eq!(
        bodies[1]["companies"][0]["passages"][0]["text"],
        json!("Company 1 is listed.")
    );
}

#[tokio::test]
async fn a_model_that_is_busy_or_not_set_up_reaches_the_caller() {
    for (error, kind) in [
        (ModelError::Unavailable, Failure::Retry),
        (ModelError::LimitReached, Failure::Retry),
        (ModelError::NotConfigured, Failure::Halt),
    ] {
        let model = StandIn::new(Replies::Failing(error));
        let failed = judge(&model)
            .rule(&call(), &prose())
            .await
            .expect_err("an error");
        assert_eq!((ModelError::of(&failed), failed.kind), (Some(error), kind));
        assert_eq!(model.asked().len(), 1, "{error:?} is not asked again here");
    }
}

#[tokio::test]
async fn an_answer_without_finds_asks_nothing() {
    let model = StandIn::new(Replies::Named);
    let request = JudgeRequest {
        answer: "Nothing about anybody.".to_owned(),
        language: None,
        companies: vec![company("acme", "Acme Booking", &[], 1)],
    };
    let ruling = judge(&model)
        .rule(&call(), &request)
        .await
        .expect("a ruling");
    assert_eq!(model.asked().len(), 0, "no request");
    assert_eq!(ruling.judged.verdicts, Vec::<Verdict>::new());
    assert_eq!(ruling.asked, Vec::<Asked>::new());
}
