// SPDX-License-Identifier: Apache-2.0
//! Pinler writes an article with a made-up model, as the old server answered (`tests/golden/api/content-writing.jsonl`).
//! Each test counts what the model was asked: an attempt spends tokens, so it is made once.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use ever_pinler_connections_api::models::{Choices, ConnectedModel, ModelName, ModelPrice, Models};
use ever_pinler_connections_api::testing::FakeModels;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing, Pieces};
use ever_pinler_core::name::{PartId, PluginId};
use ever_pinler_jobs::{Job, JobEnd, JobError};
use ever_pinler_model_api::{
    Abilities, ChatReply, ChatRequest, DataPolicy, Description, ModelChat, ModelError, ModelInfo,
    Piece, SchemaSupport,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use uuid::Uuid;

use super::*;

pub(super) const WRITER: &str = "test-writer";
const META: &str = "Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.";

/// A writing model that gives the answers it was given, in order, and keeps what it was asked.
#[derive(Debug, Clone, Default)]
pub(super) struct RecordedWriter {
    answers: Arc<Mutex<VecDeque<Answer<ChatReply>>>>,
    asked: Arc<Mutex<Vec<ChatRequest>>>,
    /// Whether it runs on this computer, where nobody is paid.
    is_local: bool,
}

impl RecordedWriter {
    /// One that runs on this computer.
    pub(super) fn on_this_computer() -> Self {
        Self {
            is_local: true,
            ..Self::default()
        }
    }

    pub(super) fn answers(&self, text: impl Into<String>) {
        self.answers_as(text, "test-model");
    }

    /// An answer the database refuses, because no text column takes the character in the name of the model.
    pub(super) fn answers_what_nobody_can_keep(&self) {
        self.answers_as("{}", "test\0model");
    }

    fn answers_as(&self, text: impl Into<String>, model: &str) {
        let mut reply = ChatReply::text(text);
        reply.model = Some(model.to_owned());
        reply.input_tokens = Some(900);
        reply.output_tokens = Some(1400);
        self.push(Ok(reply));
    }

    pub(super) fn push(&self, answer: Answer<ChatReply>) {
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.push_back(answer);
    }

    pub(super) fn asked(&self) -> Vec<ChatRequest> {
        let asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.clone()
    }
}

#[async_trait]
impl ModelChat for RecordedWriter {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Description> {
        let abilities = Abilities {
            schema: SchemaSupport::Native,
            tools: false,
            streaming: false,
            images: false,
        };
        let provider = "Example Models".to_owned();
        let outside = DataPolicy::Outside { provider };
        Ok(Description {
            abilities,
            data: if self.is_local {
                DataPolicy::ThisComputer
            } else {
                outside
            },
            default_model: Some("test-model".to_owned()),
        })
    }

    async fn complete(&self, _: &Call, request: ChatRequest) -> Answer<ChatReply> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push(request);
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        let next = answers.pop_front();
        next.unwrap_or_else(|| Err(ModelError::Unavailable.error("no answer was given")))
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

/// The made-up model as its plugin describes itself.
fn described() -> Manifest {
    let id = PluginId::from_static("test.model.writer");
    let key = CredentialField::secret("apiKey", "API key");
    Manifest::plugin(id, "Test writer", "Writes in tests.", Version::new(0, 1, 0))
        .stored_as(WRITER)
        .credentials(CredentialsSchema::new(vec![key]))
}

/// A server whose workspace connected the made-up model.
pub(super) fn connected(mut server: Server, model: &RecordedWriter) -> Server {
    let offered: Arc<dyn ModelChat> = Arc::new(model.clone());
    server.host = server
        .host
        .offer::<dyn ModelChat>(Arc::clone(&offered))
        .plugin::<dyn ModelChat>(described(), offered);
    server
}

/// The same server after its workspace switched the model off.
pub(super) fn disconnected(mut server: Server) -> Server {
    server.host = server.host.switched_off::<dyn ModelChat>();
    server
}

/// The article the made-up model writes.
pub(super) fn article() -> String {
    let words: Vec<String> = (0..320).map(|one| format!("word{one}")).collect();
    let markdown = format!(
        "Salon no-shows cost a chair a full slot.\n\n## Reminders\n\n{}",
        words.join(" ")
    );
    let article = json!({ "title": "How to cut salon no-shows", "metaDescription": META, "markdown": markdown });
    article.to_string()
}

/// A plan with a scheduled headline and a connected model.
pub(super) struct Desk {
    pub(super) plan: Plan,
    pub(super) model: RecordedWriter,
    pub(super) headline: String,
}

async fn desk() -> Desk {
    desk_with(None).await
}

/// A desk in a workspace whose owners made rules for models.
async fn desk_with(rules: Option<FakeModels>) -> Desk {
    let model = RecordedWriter::default();
    let mut server = server().await;
    if let Some(rules) = rules {
        server.host = server.host.offer::<dyn Models>(Arc::new(rules));
    }
    desk_of(connected(server, &model), model).await
}

pub(super) async fn desk_of(server: Server, model: RecordedWriter) -> Desk {
    let plan = plan_on(server);
    let settings = json!({
        "audience": "Salon owners", "avoid": ["medical advice"], "excludedCompetitors": ["Acme Booking"],
    });
    plan.done(Method::PUT, "settings", Some(settings)).await;
    let wanted = json!({ "headlines": [
        { "headline": "How to cut no-shows at a salon", "keyword": "salon no-shows" },
    ] });
    let added = plan.done(Method::POST, "headlines", Some(wanted)).await;
    let id = added["inserted"][0]["id"].as_str().expect("an id");
    let headline = format!("headlines/{id}");
    Desk {
        plan,
        model,
        headline,
    }
}

impl Desk {
    pub(super) async fn write(&self, request: Option<&str>) -> (StatusCode, Value) {
        let path = format!("{}/write", self.headline);
        let body = json!({ "writerId": WRITER });
        self.plan.keyed(&path, body, request).await
    }

    pub(super) async fn writing(&self) -> Value {
        let path = format!("{}/writing", self.headline);
        self.plan.done(Method::GET, &path, None).await
    }

    pub(super) async fn state(&self) -> Value {
        let headline = self.plan.done(Method::GET, &self.headline, None).await;
        headline["state"].clone()
    }

    /// The queued job of an attempt.
    fn job(&self, attempt: &Value) -> Job {
        let id = attempt["id"]
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok());
        let mut jobs = self.plan.server.host.jobs().into_iter();
        jobs.find(|job| job.record == id)
            .expect("the job of the attempt")
    }

    pub(super) async fn work(&self, attempt: &Value) -> Result<(), JobError> {
        let cx = self.plan.server.host.context(&ContentModule);
        let declared = ContentModule.jobs();
        declared[0].handler.run(&cx, &self.job(attempt)).await
    }

    async fn ended(&self, attempt: &Value, end: JobEnd) {
        let cx = self.plan.server.host.context(&ContentModule);
        let declared = ContentModule.jobs();
        let job = self.job(attempt);
        let ended = declared[0].handler.ended(&cx, &job, &end).await;
        ended.expect("the attempt ends");
    }
}

#[tokio::test]
async fn pinler_writes_a_scheduled_headline_with_the_connected_model() {
    let desk = desk().await;
    let writing = format!("{}/writing", desk.headline);
    let never = desk.plan.refusal(Method::GET, &writing, None).await;
    let sentence = "Pinler was not asked to write this headline.";
    assert_eq!(never, (404, sentence.to_owned()));

    let (status, queued) = desk.write(None).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{queued}");
    assert_eq!(
        (&queued["state"], &queued["requestedAt"]),
        (&json!("queued"), &json!(NOW))
    );
    assert_eq!(desk.state().await, "writing");
    let (_, again) = desk.write(None).await;
    assert_eq!(again["id"], queued["id"], "asking again changes nothing");
    let queue = desk.plan.done(Method::GET, "queue", None).await;
    let shown = json!({ "state": "queued", "writerId": WRITER, "error": null, "requestedAt": NOW });
    assert_eq!(queue["items"][0]["writing"], shown);
    assert!(desk.model.asked().is_empty(), "nobody asked the model yet");

    desk.model.answers(article());
    desk.work(&queued).await.expect("written");
    desk.work(&queued).await.expect("nothing left to do");
    let asked = desk.model.asked();
    assert_eq!(asked.len(), 1, "one attempt asks once");
    assert_eq!(asked[0].max_tokens, 32_000);
    assert!(asked[0].schema.is_some());
    let done = desk.writing().await;
    let expected = json!({
        "id": queued["id"], "headlineId": queued["headlineId"], "writerId": WRITER, "state": "done", "error": null,
        "articleId": done["articleId"], "model": "test-model", "inputTokens": 900, "outputTokens": 1400,
        "requestedAt": NOW, "startedAt": NOW, "finishedAt": NOW,
    });
    assert_eq!(done, expected);
    let id = done["articleId"].as_str().expect("the draft");
    let article = format!("articles/{id}");
    let draft = desk.plan.done(Method::GET, &article, None).await;
    assert_eq!(draft["title"], "How to cut salon no-shows");
    assert_eq!(draft["slug"], "how-to-cut-no-shows-at-a-salon");
    assert_eq!(
        (&draft["origin"], &draft["state"]),
        (&json!("pinler"), &json!("draft"))
    );
    assert_eq!(desk.state().await, "written");
    let (status, refused) = desk.write(None).await;
    let sentence = "Only a scheduled headline can be written. This one is written.";
    assert_eq!(
        (status, &refused["message"]),
        (StatusCode::CONFLICT, &json!(sentence))
    );
}

#[tokio::test]
async fn a_failed_attempt_hands_the_headline_back_to_the_queue() {
    let desk = desk().await;
    let limited = "Test writer is over its rate limit.";
    let failed = ModelError::Unavailable.error("429").person(limited);
    desk.model.push(Err(failed));
    let (_, first) = desk.write(None).await;
    desk.work(&first).await.expect_err("the log says why");
    let writing = desk.writing().await;
    assert_eq!(
        (&writing["state"], &writing["error"]),
        (&json!("failed"), &json!(limited))
    );
    assert_eq!(writing["model"], json!(null));
    assert_eq!(desk.state().await, "scheduled");

    desk.model.answers("Here is your article.");
    let (_, second) = desk.write(None).await;
    assert_ne!(second["id"], first["id"], "every attempt keeps its row");
    desk.work(&second).await.expect("an answer nobody can read");
    let writing = desk.writing().await;
    let sentence = "The model answered with something other than an article. Try again.";
    assert_eq!(writing["error"], sentence);
    assert_eq!(
        (&writing["model"], &writing["outputTokens"]),
        (&json!("test-model"), &json!(1400))
    );
    assert_eq!(desk.state().await, "scheduled");
}

#[tokio::test]
async fn an_attempt_that_was_cut_off_is_never_made_again() {
    let desk = desk().await;
    let (_, attempt) = desk.write(None).await;
    desk.model.answers_what_nobody_can_keep();
    let failed = desk.work(&attempt).await;
    failed.expect_err("the answer could not be kept");
    assert_eq!(desk.writing().await["state"], "running");
    desk.ended(&attempt, JobEnd::PastLimit).await;
    let writing = desk.writing().await;
    let sentence =
        "Writing was interrupted. Check the model usage on your account before asking again.";
    assert_eq!(
        (&writing["state"], &writing["error"]),
        (&json!("failed"), &json!(sentence))
    );
    assert_eq!(desk.state().await, "scheduled");
    desk.work(&attempt).await.expect("nothing left to do");
    assert_eq!(desk.model.asked().len(), 1);
    desk.ended(&attempt, JobEnd::Cancelled).await;
    assert_eq!(
        desk.writing().await["error"],
        sentence,
        "the first end stays"
    );
}

#[tokio::test]
async fn an_attempt_that_failed_for_another_reason_says_so() {
    let desk = desk().await;
    let (_, attempt) = desk.write(None).await;
    let log = "the database went away".to_owned();
    let end = JobEnd::Failed { log };
    desk.ended(&attempt, end.clone()).await;
    let writing = desk.writing().await;
    let sentence = "Pinler could not finish this article. Try again.";
    assert_eq!(writing["error"], sentence);
    assert_eq!(desk.state().await, "scheduled");

    // The model answered and was paid, and the database failed after that.
    let (_, paid) = desk.write(None).await;
    desk.model.answers_what_nobody_can_keep();
    let failed = desk.work(&paid).await;
    failed.expect_err("the answer could not be kept");
    desk.ended(&paid, end).await;
    let sentence =
        "Writing was interrupted. Check the model usage on your account before asking again.";
    assert_eq!(desk.writing().await["error"], sentence);
}

#[tokio::test]
async fn a_lost_answer_is_read_again_after_the_model_was_disconnected() {
    let mut desk = desk().await;
    let (_, first) = desk.write(Some("the-click")).await;
    desk.plan.server = disconnected(desk.plan.server);
    let (status, again) = desk.write(Some("the-click")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{again}");
    assert_eq!(again["id"], first["id"]);
    let (status, _) = desk.write(Some("another-click")).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a new request needs the model"
    );
}

#[test]
fn the_demo_asks_no_model_and_reads_a_price() {
    let sentence =
        "The demo does not write with AI. Open your own workspace to use a connected writer.";
    assert_eq!(
        demo_refusal("post", "headlines/{headlineId}/write"),
        sentence
    );
    let price = demo_refusal("get", "headlines/{headlineId}/writing/price");
    assert_eq!(price, Value::Null);
}

#[tokio::test]
async fn the_writing_models_say_what_connects_them() {
    let desk = desk().await;
    let server = &desk.plan.server;
    let (status, writers) = server
        .send(&desk.plan.person, Method::GET, "/v1/writers", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{writers}");
    let expected = json!([{
        "id": WRITER, "name": "Test writer", "configured": true, "enabled": true,
        "credentialFields": [{ "name": "apiKey", "label": "API key", "secret": true, "required": true }],
    }]);
    assert_eq!(writers, expected);
}

#[tokio::test]
async fn a_lost_answer_and_a_second_click_start_one_attempt() {
    let desk = desk().await;
    let request = "price-of-the-first-click";
    let (_, first) = desk.write(Some(request)).await;
    let (_, second) = desk.write(Some(request)).await;
    assert_eq!(second["id"], first["id"]);
    desk.model.answers("no article");
    desk.work(&first).await.expect("an answer nobody can read");
    // The headline waits again, and the same request still answers the attempt it started.
    let (status, third) = desk.write(Some(request)).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        (&third["id"], &third["state"]),
        (&first["id"], &json!("failed"))
    );
    assert_eq!(desk.state().await, "scheduled");
    let (_, new) = desk.write(Some("price-of-the-second-click")).await;
    assert_ne!(new["id"], first["id"], "a new request is a new attempt");
    assert_eq!(desk.model.asked().len(), 1);
}

#[tokio::test]
async fn a_key_that_started_an_attempt_is_refused_for_another_model() {
    const OTHER: &str = "other-writer";
    let model = RecordedWriter::default();
    let mut server = connected(server().await, &model);
    let id = PluginId::from_static("test.model.other");
    let version = Version::new(0, 1, 0);
    let other = Manifest::plugin(id, "Other writer", "Writes in tests.", version);
    let offered: Arc<dyn ModelChat> = Arc::new(model.clone());
    let other = other.stored_as(OTHER);
    server.host = server.host.plugin::<dyn ModelChat>(other, offered);
    let desk = desk_of(server, model).await;
    let (_, first) = desk.write(Some("the-key")).await;
    let path = format!("{}/write", desk.headline);
    let asked = json!({ "writerId": OTHER });
    let (status, refused) = desk.plan.keyed(&path, asked, Some("the-key")).await;
    let sentence = "This idempotency key belongs to another request.";
    assert_eq!(
        (status, &refused["message"]),
        (StatusCode::CONFLICT, &json!(sentence))
    );
    assert_eq!(desk.writing().await["id"], first["id"]);
}

#[tokio::test]
async fn the_draft_of_a_person_wins_over_the_one_of_the_model() {
    let desk = desk().await;
    let (_, before) = desk.write(None).await;
    let draft = json!({ "title": "Mine", "metaDescription": META, "markdown": "My own words." });
    let path = format!("{}/article", desk.headline);
    let (status, mine) = desk.plan.call(Method::POST, &path, Some(draft)).await;
    assert_eq!(status, StatusCode::CREATED, "{mine}");
    desk.work(&before).await.expect("nothing to write");
    assert!(
        desk.model.asked().is_empty(),
        "nobody pays for a second article"
    );
    let writing = desk.writing().await;
    let sentence = "Only a scheduled headline can get an article. This one is written.";
    assert_eq!(
        (&writing["state"], &writing["error"]),
        (&json!("failed"), &json!(sentence))
    );
    assert_eq!(desk.state().await, "written");
}

#[tokio::test]
async fn a_person_sees_what_an_article_uses_before_it_starts() {
    let desk = desk().await;
    let path = format!("{}/writing/price?writerId={WRITER}", desk.headline);
    let price = desk.plan.done(Method::GET, &path, None).await;
    let sent = price["charactersSent"].as_u64().expect("a number");
    let expected = json!({
        "writerId": WRITER, "most": [{ "amount": 32_000, "unit": "tokens in the answer" }],
        "mostUsd": null, "service": "Example Models", "charactersSent": sent, "longestSeconds": 900,
        "month": { "month": "2026-03", "units": 1, "reservedUnits": 0, "limit": null, "remaining": null },
    });
    assert_eq!(price, expected);
    assert_eq!(desk.model.asked().len(), 0);
    let (_, attempt) = desk.write(None).await;
    desk.model.answers(article());
    desk.work(&attempt).await.expect("written");
    let messages = &desk.model.asked()[0].messages;
    let asked: usize = messages.iter().map(|one| one.content.chars().count()).sum();
    assert_eq!(
        u64::try_from(asked).ok(),
        Some(sent),
        "the price is of this very request"
    );
}

/// The rules of a workspace that connected the made-up model.
fn rules(choices: Choices) -> FakeModels {
    let rules = FakeModels::new();
    let [acme, _] = two_workspaces();
    let connected = ConnectedModel {
        plugin: described().id,
        title: "Test writer".to_owned(),
        on_this_computer: false,
    };
    rules.connect(acme.id, connected);
    rules.save(acme.id, None, choices);
    rules
}

#[tokio::test]
async fn a_model_the_owners_do_not_allow_is_never_asked() {
    let other = PartId::from_static("test.model.other");
    let not_on_the_list = Choices {
        allowed: Some(vec![ModelName::of(other)]),
        ..Choices::default()
    };
    let only_free = Choices {
        only_free: true,
        ..Choices::default()
    };
    for (choices, status) in [(not_on_the_list, 403), (only_free, 409)] {
        let desk = desk_with(Some(rules(choices))).await;
        let price = format!("{}/writing/price?writerId={WRITER}", desk.headline);
        let priced = desk.plan.refusal(Method::GET, &price, None).await;
        assert_eq!(priced.0, status, "{}", priced.1);
        let write = format!("{}/write", desk.headline);
        let body = Some(json!({ "writerId": WRITER }));
        let refused = desk.plan.refusal(Method::POST, &write, body).await;
        assert_eq!(refused, priced, "the start says what the price said");
        assert_eq!(desk.state().await, "scheduled");
        assert_eq!(desk.model.asked().len(), 0);
    }
}

#[tokio::test]
async fn a_rule_made_after_the_start_ends_the_attempt_before_it_costs_anything() {
    let choices = rules(Choices::default());
    let desk = desk_with(Some(choices.clone())).await;
    let (_, attempt) = desk.write(None).await;
    let [acme, _] = two_workspaces();
    let only_free = Choices {
        only_free: true,
        ..Choices::default()
    };
    choices.save(acme.id, None, only_free);
    desk.work(&attempt).await.expect("ended with a sentence");
    let writing = desk.writing().await;
    let sentence = writing["error"].as_str().expect("a sentence");
    assert!(
        sentence.starts_with("This workspace only uses models that cost nothing"),
        "{sentence}"
    );
    assert_eq!(
        (&writing["state"], desk.state().await),
        (&json!("failed"), json!("scheduled"))
    );
    assert_eq!(desk.model.asked().len(), 0);
}

#[tokio::test]
async fn the_price_an_owner_wrote_counts_and_the_model_on_the_list_is_asked() {
    let name = ModelName::named(described().id, "small-1");
    // 1 US dollar for a million units of text that go in, and 5 for those that come out.
    let price = ModelPrice {
        input: 1_000_000,
        output: 5_000_000,
        written_on: None,
    };
    let choices = Choices {
        allowed: Some(vec![name.clone()]),
        prices: [(name, price)].into(),
        ..Choices::default()
    };
    let desk = desk_with(Some(rules(choices))).await;
    let path = format!("{}/writing/price?writerId={WRITER}", desk.headline);
    let priced = desk.plan.done(Method::GET, &path, None).await;
    let most = priced["mostUsd"].as_f64().expect("a price");
    // 32,000 units come out at the most, which is 16 cents. What goes in adds less than two.
    assert!((0.16..0.18).contains(&most), "{most}");
    let (_, attempt) = desk.write(None).await;
    desk.model.answers(article());
    desk.work(&attempt).await.expect("written");
    let asked = desk.model.asked();
    assert_eq!(asked[0].model.as_deref(), Some("small-1"));
}

#[tokio::test]
async fn a_model_that_is_not_there_is_named_before_anything_starts() {
    let plan = plan().await;
    let ids = plan.add(&["Gift cards"]).await;
    let path = format!("headlines/{}/write", ids[0]);
    let refused = plan.refusal(Method::POST, &path, Some(json!({ "writerId": WRITER })));
    assert_eq!(
        refused.await,
        (404, "Writing model was not found.".to_owned())
    );
    let refused = plan.refusal(
        Method::POST,
        &path,
        Some(json!({ "writerId": "Not An Id" })),
    );
    let sentence = "writerId must match /^[a-z][a-z0-9-]{1,63}$/ regular expression";
    assert_eq!(refused.await, (400, sentence.to_owned()));
}
