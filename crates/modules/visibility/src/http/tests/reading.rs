// SPDX-License-Identifier: Apache-2.0
//! The reading of stored answers: by name without a model, by the model of the project with "knows nothing" ruled, only
//! the companies that changed asked again, and ten thousand answers read again after a new other name.

use std::time::Instant;

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_jobs::JobHandler as _;
use ever_pinler_judge_model::NAMES_VERSION;
use ever_pinler_model_api::ChatReply;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use sea_orm::{QueryOrder, QuerySelect};
use serde_json::{Value, json};
use time::Duration;

use super::sampling::job;
use super::{Server, server, server_with, the_brand};
use crate::VisibilityModule;
use crate::reading::{READ, ReadAnswers};
use crate::tables::answers::answer;
use crate::tables::judged::verdict;
use crate::tables::kinds::{
    AnswerFormat, AnswerSource, CallKind, CallOutcome, MentionState, SearchesState, SetupState,
    Tone,
};
use crate::tables::setup::brand;
use crate::tables::work::{model_call, rebuild, setup_run};

/// The answers of the proof, and the most time they may take after a new other name.
const MANY: usize = 10_000;
const TEN_MINUTES: std::time::Duration = std::time::Duration::from_secs(600);

impl Server {
    pub(super) async fn txn(&self) -> ever_pinler_db::TenantTxn {
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let app = self.database.app().await;
        app.tenant_txn(&scope).await.expect("a transaction")
    }

    /// Saves the brand and gives the id of its company.
    pub(super) async fn brand_company(&self, brand: Value) -> Uuid {
        let (status, saved) = self
            .send(&self.owner, Method::PUT, "/brand", Some(brand))
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        saved["company"]["id"]
            .as_str()
            .and_then(|id| id.parse().ok())
            .expect("the brand's company")
    }

    /// Lets `made-up-model-1` read the answers of the project.
    pub(super) async fn judged_by_its_model(&self) {
        self.judged_by("made-up-model-1").await;
    }

    /// Chooses this model to read the answers and to label the prompts, without reading anything again.
    pub(super) async fn judged_by(&self, model: &str) {
        let txn = self.txn().await;
        let chosen = brand::Entity::update_many()
            .col_expr(brand::Column::JudgePluginId, Expr::value("ever.model.fake"))
            .col_expr(brand::Column::JudgeModel, Expr::value(model))
            .filter(brand::Column::ProjectId.eq(self.project))
            .exec(txn.conn())
            .await
            .expect("the brand");
        assert_eq!(chosen.rows_affected, 1, "the project has a brand");
        txn.commit().await.expect("committed");
    }

    /// Records set-up research of the project that this model gave a draft for.
    pub(super) async fn drafted_by(&self, model: &str) {
        let txn = self.txn().await;
        setup_run::ActiveModel {
            id: Set(SystemIds.next()),
            workspace_id: Set(two_workspaces()[0].id.uuid()),
            project_id: Set(self.project),
            state: Set(SetupState::Done),
            plugin_id: Set("ever.model.fake".to_owned()),
            chosen_model: Set(Some(model.to_owned())),
            message: Set(None),
            draft: Set(Some(json!({ "brand": { "name": "Acme Booking" } }))),
            call_id: Set(None),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        }
        .insert(txn.conn())
        .await
        .expect("a set-up run");
        txn.commit().await.expect("committed");
    }

    /// Stores answers of the set-up's prompt and engine with these texts, received a minute apart from the newest, and
    /// queues them as new ones.
    pub(super) async fn store_answers(
        &self,
        texts: &[String],
        newest: time::OffsetDateTime,
    ) -> Vec<Uuid> {
        let txn = self.txn().await;
        let workspace = two_workspaces()[0].id.uuid();
        let mut ids = Vec::with_capacity(texts.len());
        let rows: Vec<answer::ActiveModel> = (0_i64..)
            .zip(texts)
            .map(|(place, text)| {
                let id = SystemIds.next();
                ids.push(id);
                let received_at = newest - Duration::minutes(place);
                answer::ActiveModel {
                    id: Set(id),
                    workspace_id: Set(workspace),
                    project_id: Set(self.project),
                    slot_id: Set(None),
                    prompt_id: Set(self.setup.prompt),
                    engine_id: Set(self.setup.engine),
                    plugin_id: Set("ever.answer.fake".to_owned()),
                    model_version: Set(None),
                    country: Set("US".to_owned()),
                    language: Set("en".to_owned()),
                    asked_at: Set(received_at),
                    received_at: Set(received_at),
                    text: Set(text.clone()),
                    format: Set(AnswerFormat::Markdown),
                    refused: Set(Some(false)),
                    searches_state: Set(SearchesState::NotOffered),
                    source: Set(AnswerSource::Imported),
                    source_ref: Set(format!("read:{id}")),
                    derived_version: Set(0),
                    reported_cost: Set(None),
                    created_at: Set(TEST_NOW),
                    updated_at: Set(TEST_NOW),
                }
            })
            .collect();
        for chunk in rows.chunks(1_000) {
            answer::Entity::insert_many(chunk.to_vec())
                .exec_without_returning(txn.conn())
                .await
                .expect("answers");
        }
        let queued = ids.iter().map(|answer| rebuild::ActiveModel {
            id: Set(SystemIds.next()),
            workspace_id: Set(workspace),
            project_id: Set(self.project),
            answer_id: Set(*answer),
            reason: Set("new_answer".to_owned()),
            priority: Set(0),
            stamp: Set(0),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        });
        let queued: Vec<rebuild::ActiveModel> = queued.collect();
        for chunk in queued.chunks(1_000) {
            rebuild::Entity::insert_many(chunk.to_vec())
                .exec_without_returning(txn.conn())
                .await
                .expect("queued");
        }
        txn.commit().await.expect("committed");
        ids
    }

    /// Runs one turn of the reading of the project.
    pub(super) async fn read_turn(&self) {
        let cx = self.host.context(&VisibilityModule);
        ReadAnswers
            .run(&cx, &job(READ, self.project))
            .await
            .expect("a turn read");
    }

    /// When the answers read since the last change of names were received, and when those still waiting were.
    async fn read_and_waiting(&self) -> (Vec<time::OffsetDateTime>, Vec<time::OffsetDateTime>) {
        let txn = self.txn().await;
        let waiting: Vec<Uuid> = rebuild::Entity::find()
            .select_only()
            .column(rebuild::Column::AnswerId)
            .into_tuple()
            .all(txn.conn())
            .await
            .expect("waiting");
        let answers = answer::Entity::find()
            .all(txn.conn())
            .await
            .expect("answers");
        let (waiting, read): (Vec<answer::Model>, Vec<answer::Model>) = answers
            .into_iter()
            .partition(|one| waiting.contains(&one.id));
        let received =
            |found: Vec<answer::Model>| found.into_iter().map(|one| one.received_at).collect();
        (received(read), received(waiting))
    }

    async fn verdicts_of(&self, answer: Uuid) -> Vec<verdict::Model> {
        let mut found: Vec<verdict::Model> = self
            .verdicts()
            .await
            .into_iter()
            .filter(|one| one.answer_id == answer)
            .collect();
        found.sort_by_key(|one| (one.position.is_none(), one.position, one.company_id));
        found
    }

    /// The calls of the judge written since these were.
    async fn judge_calls_since(&self, before: &[model_call::Model]) -> Vec<model_call::Model> {
        let calls = self.judge_calls().await.into_iter();
        let new = calls.filter(|one| !before.iter().any(|old| old.id == one.id));
        new.collect()
    }

    async fn judge_calls(&self) -> Vec<model_call::Model> {
        let txn = self.txn().await;
        model_call::Entity::find()
            .filter(model_call::Column::Kind.eq(CallKind::Judge))
            .order_by_asc(model_call::Column::CreatedAt)
            .all(txn.conn())
            .await
            .expect("calls")
    }
}

/// The reply of the model: the verdicts as it writes them.
fn replied(verdicts: &Value) -> ChatReply {
    let mut reply = ChatReply::text(json!({ "verdicts": verdicts }).to_string());
    reply.model = Some("made-up-model-1".to_owned());
    reply.input_tokens = Some(420);
    reply.output_tokens = Some(90);
    reply
}

fn stored(text: &str, start: Option<i32>, end: Option<i32>) -> String {
    let (Some(start), Some(end)) = (start, end) else {
        return String::new();
    };
    let start = usize::try_from(start).expect("a place");
    let end = usize::try_from(end).expect("a place");
    text.chars().skip(start).take(end - start).collect()
}

#[tokio::test]
async fn a_new_answer_is_read_by_name_when_no_model_judges() {
    let server = server().await;
    let acme = server.brand_company(the_brand()).await;
    assert!(
        server.host.jobs().iter().any(|one| one.kind == READ),
        "a new name queues the reading"
    );
    let calls = server.judge_calls().await;
    server.read_turn().await;
    let birch = server.setup.company;
    assert_eq!(server.rebuilds().await.len(), 0, "the queue is read");
    let answers: Vec<Uuid> = server
        .verdicts()
        .await
        .iter()
        .map(|one| one.answer_id)
        .collect();
    let read = server.verdicts_of(answers[0]).await;
    let states: Vec<(Uuid, MentionState, Option<i32>)> = read
        .iter()
        .map(|one| (one.company_id, one.state, one.position))
        .collect();
    assert_eq!(
        states,
        [
            (birch, MentionState::Named, Some(1)),
            (acme, MentionState::NotNamed, None)
        ]
    );
    let named = &read[0];
    assert_eq!(named.judge_version, NAMES_VERSION);
    assert_eq!(
        (named.tone, named.recommended),
        (None, false),
        "by name only"
    );
    assert_eq!((named.first_offset, named.mention_count), (Some(0), 1));
    let text = "Birch Schedule is the choice of most salons.";
    assert_eq!(stored(text, named.passage_start, named.passage_end), text);
    let asked = server.judge_calls_since(&calls).await;
    assert_eq!(asked.len(), 0, "no model was asked");
}

/// What the model of the project read first: the answer saying it knows nothing of the brand.
struct FirstRead {
    server: Server,
    acme: Uuid,
    birch: Uuid,
    unknown: Uuid,
    text: String,
    /// The calls of the judge before the first read.
    calls: Vec<model_call::Model>,
}

/// A brand judged by the model of its project, and one new answer that says it knows nothing of it, read once.
async fn read_by_the_model() -> FirstRead {
    let server = server_with(r#"{"answers": []}"#).await;
    let acme = server.brand_company(the_brand()).await;
    server.judged_by_its_model().await;
    let birch = server.setup.company;
    let text =
        "I have no information about Acme Booking. Birch Schedule takes deposits.".to_owned();
    let newest = TEST_NOW + Duration::minutes(5);
    let [unknown] = server
        .store_answers(std::slice::from_ref(&text), newest)
        .await[..]
    else {
        unreachable!("one answer");
    };
    let calls = server.judge_calls().await;
    server.model.reply_next(replied(&json!([
        {
            "company": acme.to_string(), "state": "knows_nothing", "recommended": false, "tone": null,
            "state_confidence": 0.95, "tone_confidence": null, "passage": 1,
        },
        {
            "company": birch.to_string(), "state": "named", "recommended": true, "tone": "positive",
            "state_confidence": 0.9, "tone_confidence": 0.8, "passage": 2,
        },
    ])));
    server.read_turn().await;
    FirstRead {
        server,
        acme,
        birch,
        unknown,
        text,
        calls,
    }
}

#[tokio::test]
async fn the_model_of_the_project_rules_and_an_engine_that_knows_nothing_is_counted() {
    let FirstRead {
        server,
        acme,
        birch,
        unknown,
        text,
        calls,
    } = read_by_the_model().await;

    let asked = server.model.asked();
    assert_eq!(asked.len(), 1, "one request for the answer");
    assert_eq!(asked[0].temperature, Some(0.0));
    assert_eq!(asked[0].model.as_deref(), Some("made-up-model-1"));
    let read = server.verdicts_of(unknown).await;
    let ruled: Vec<(Uuid, MentionState, Option<Tone>, bool)> = read
        .iter()
        .map(|one| (one.company_id, one.state, one.tone, one.recommended))
        .collect();
    assert_eq!(
        ruled,
        [
            (birch, MentionState::Named, Some(Tone::Positive), true),
            (acme, MentionState::KnowsNothing, None, false),
        ]
    );
    assert!(
        read[0].judge_version.starts_with("model-"),
        "{}",
        read[0].judge_version
    );
    let evidence = stored(&text, read[1].passage_start, read[1].passage_end);
    assert_eq!(evidence, "I have no information about Acme Booking.");
    let calls = server.judge_calls_since(&calls).await;
    let counted: Vec<(CallOutcome, Option<i64>, Option<i64>)> = calls
        .iter()
        .map(|one| (one.outcome, one.input_tokens, one.output_tokens))
        .collect();
    assert_eq!(counted, [(CallOutcome::Answered, Some(420), Some(90))]);

    let (status, listed) = server
        .send(&server.owner, Method::GET, "/engines", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let engines = listed["engines"].as_array().cloned().unwrap_or_default();
    let engine = engines.iter().find(|one| one["route"] == "fake-search");
    let outcomes = engine.map(|one| one["outcomes"]["knowsNothing"].clone());
    assert_eq!(
        outcomes,
        Some(json!(1)),
        "the engine said it does not know the brand"
    );
}

#[tokio::test]
async fn a_company_whose_names_stay_is_not_judged_again() {
    let FirstRead {
        server,
        acme,
        birch,
        ..
    } = read_by_the_model().await;
    let ruled = |company: Uuid| {
        replied(&json!([{
            "company": company.to_string(), "state": "named", "recommended": false, "tone": "neutral",
            "state_confidence": 0.9, "tone_confidence": 0.7, "passage": 1,
        }]))
    };
    let save = async |names: Value, description: &str| {
        server.host.clock().advance(Duration::minutes(1));
        let body = json!({ "id": birch, "name": names[0], "otherNames": [names[1], names[2]], "description": description });
        let (status, saved) = server
            .send(&server.owner, Method::POST, "/companies", Some(body))
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
    };
    save(json!(["Birch Schedule", "Birch", "Birch Booking"]), "").await;
    for _ in 0..2 {
        server.model.reply_next(ruled(birch));
    }
    server.read_turn().await;
    let asked = server.model.asked().len();
    assert_eq!(asked, 3, "a new name is judged in both answers");

    let turned = json!(["Birch Booking", "Birch Schedule", "Birch"]);
    save(turned, "Booking for salons").await;
    assert_eq!(server.rebuilds().await.len(), 0, "nothing to read again");

    server.host.clock().advance(Duration::minutes(1));
    let mut brand = the_brand();
    brand["otherNames"] = json!(["Acme Salons"]);
    server.brand_company(brand).await;
    server.model.reply_next(ruled(acme));
    server.read_turn().await;
    assert_eq!(server.rebuilds().await.len(), 0, "both answers are read");
    let requests = server.model.asked();
    let companies: Vec<Value> = requests[asked..]
        .iter()
        .map(|request| {
            let body: Value = serde_json::from_str(&request.messages[1].content).expect("a body");
            body["companies"].clone()
        })
        .collect();
    assert_eq!(companies.len(), 1, "only where the brand is named");
    let ids: Vec<&Value> = companies[0]
        .as_array()
        .expect("companies")
        .iter()
        .map(|one| &one["id"])
        .collect();
    assert_eq!(ids, [&json!(acme)], "a new description judges nobody again");
}

#[tokio::test]
async fn only_the_companies_that_changed_go_back_to_the_judge() {
    let FirstRead {
        server,
        birch,
        unknown,
        ..
    } = read_by_the_model().await;
    server.host.clock().advance(Duration::minutes(1));
    let (status, saved) = server
        .send(
            &server.owner,
            Method::POST,
            "/companies",
            Some(json!({ "id": birch, "name": "Birch Schedule", "otherNames": ["Birch", "Birch Booking"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    for _ in 0..2 {
        server.model.reply_next(replied(&json!([{
            "company": birch.to_string(), "state": "named", "recommended": false, "tone": "neutral",
            "state_confidence": 0.9, "tone_confidence": 0.7, "passage": 1,
        }])));
    }
    server.read_turn().await;
    let asked = server.model.asked();
    let companies: Vec<usize> = asked[1..]
        .iter()
        .map(|request| {
            let body: Value = serde_json::from_str(&request.messages[1].content).expect("a body");
            body["companies"].as_array().map_or(0, Vec::len)
        })
        .collect();
    assert_eq!(
        companies,
        [1, 1],
        "only the company that changed, in both answers"
    );
    let again = server.verdicts_of(unknown).await;
    assert_eq!(
        again[0].tone,
        Some(Tone::Neutral),
        "the changed company is ruled again"
    );
    assert_eq!(
        again[1].state,
        MentionState::KnowsNothing,
        "the verdict that holds stays"
    );
}

#[tokio::test]
async fn a_domain_that_moves_asks_no_model_and_takes_no_tone_away() {
    let FirstRead {
        server,
        acme,
        birch,
        ..
    } = read_by_the_model().await;
    let desk = "salon-desk.example.org";
    let text = format!("Birch Schedule takes deposits. So does {desk}.");
    let newest = TEST_NOW + Duration::minutes(6);
    let stored = server.store_answers(&[text], newest).await[0];
    server.model.reply_next(replied(&json!([{
        "company": birch.to_string(), "state": "named", "recommended": true, "tone": "positive",
        "state_confidence": 0.9, "tone_confidence": 0.8, "passage": 1,
    }])));
    server.read_turn().await;
    let txn = server.txn().await;
    rebuild::Entity::delete_many()
        .exec(txn.conn())
        .await
        .expect("nothing else waits");
    txn.commit().await.expect("committed");
    let asked = server.model.asked().len();

    let mut read = Vec::new();
    for company in [birch, acme] {
        let (status, said) = server.mark(desk, Some(company)).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
        while !server.rebuilds().await.is_empty() {
            server.read_turn().await;
        }
        let of = |rows: Vec<verdict::Model>, company: Uuid| {
            let mut rows = rows.into_iter();
            let row = rows.find(|one| one.company_id == company);
            row.map(|one| (one.state, one.tone, one.mention_count))
        };
        let rows = server.verdicts_of(stored).await;
        read.push((of(rows.clone(), birch), of(rows, acme)));
    }
    let birch_named = |count| Some((MentionState::Named, Some(Tone::Positive), count));
    assert_eq!(
        read,
        [
            (birch_named(2), Some((MentionState::NotNamed, None, 0))),
            (birch_named(1), Some((MentionState::Named, None, 1))),
        ]
    );
    assert_eq!(server.model.asked().len(), asked, "no model was asked");
}

#[tokio::test]
async fn ten_thousand_answers_are_right_within_ten_minutes_after_a_new_other_name() {
    let server = server().await;
    let acme = server.brand_company(the_brand()).await;
    server.read_turn().await;
    let texts: Vec<String> = (0..MANY)
        .map(|number| {
            format!("For deposits, salons in town {number} pick Zenith Salon. It sends reminders.")
        })
        .collect();
    server
        .store_answers(&texts, TEST_NOW - Duration::seconds(30))
        .await;
    while !server.rebuilds().await.is_empty() {
        server.read_turn().await;
    }
    let named = |verdicts: &[verdict::Model]| {
        verdicts
            .iter()
            .filter(|one| one.company_id == acme && one.state == MentionState::Named)
            .count()
    };
    assert_eq!(
        named(&server.verdicts().await),
        0,
        "the new name is not known yet"
    );

    server.host.clock().advance(Duration::minutes(1));
    let mut renamed = the_brand();
    renamed["otherNames"] = json!(["Acme", "Zenith Salon"]);
    let started = Instant::now();
    server.brand_company(renamed).await;
    server.read_turn().await;
    let (read, waiting) = server.read_and_waiting().await;
    assert_eq!(read.len(), 500, "one turn");
    let oldest_read = read.iter().min();
    let newest_waiting = waiting.iter().max();
    assert!(oldest_read >= newest_waiting, "the newest first");
    let mut turns = 1;
    while !server.rebuilds().await.is_empty() {
        server.read_turn().await;
        turns += 1;
    }
    let took = started.elapsed();
    assert!(took < TEN_MINUTES, "{MANY} answers took {took:?}");
    assert_eq!(
        named(&server.verdicts().await),
        MANY,
        "every answer names the brand now"
    );
    assert_eq!(
        turns,
        MANY.div_ceil(500) + 1,
        "with the stored answer of the set-up"
    );
}
