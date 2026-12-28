// SPDX-License-Identifier: Apache-2.0
//! The import of answers asked before, from a source that keeps 90 days of answers of a project, ten a page: they come
//! in once with their engine, prompt, market and time, and reading the source again brings only what is new.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use axum::http::{Method, StatusCode};
use ever_pinler_answer_engine_api::{EngineAnswer, EngineKind, Link, Market, SearchesOffer};
use ever_pinler_answer_history_api::{
    AnswerHistory, HistoryCount, HistoryPage, StoredAnswer, StoredAnswers, checked_limit,
};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_jobs::{JobError, JobHandler as _};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::QueryOrder;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};

use super::sampling::job;
use super::{Server, server_with_history};
use crate::VisibilityModule;
use crate::importing::{IMPORT, ImportAnswers};
use crate::tables::answers::{answer, answer_search, citation};
use crate::tables::kinds::{AnswerSource, EngineKind as Stored, PromptSource};
use crate::tables::setup::{engine, prompt};
use crate::tables::work::rebuild;

/// The plugin id the test host gives what a test offers.
const PLUGIN: &str = "offered-by-the-test";
/// The project as the source names it.
const SOURCE_PROJECT: &str = "salon-project";
/// The most answers the source gives a page, fewer than asked, as a source may.
const SOURCE_PAGE: usize = 10;
/// The days the source keeps.
pub(super) const DAYS: i64 = 90;

/// The first day the source keeps: 90 days before the test's now.
pub(super) fn first_day() -> OffsetDateTime {
    TEST_NOW - Duration::days(DAYS)
}

/// The two answers of a day: an app in the United States, and a model that searches in Germany.
fn day(number: i64) -> [StoredAnswer; 2] {
    let asked_at = first_day() + Duration::days(number);
    let mut app = EngineAnswer::plain(
        "Acme Booking is the most named tool for salons.",
        SearchesOffer::Hidden,
    );
    app.links.push(Link {
        url: "https://acme.test/?utm_source=chat".to_owned(),
        title: None,
    });
    let mut search = EngineAnswer::plain(
        "Birch Studio und Acme Booking werden am häufigsten genannt.",
        SearchesOffer::Shown,
    );
    search.searches.queries = vec!["salon buchungssoftware".to_owned()];
    search.links.push(Link {
        url: "https://reviews.example.com/salon-apps".to_owned(),
        title: Some("Salon apps compared".to_owned()),
    });
    [
        StoredAnswer {
            source_id: format!("run-{number}-app"),
            engine: "chat-app".to_owned(),
            kind: EngineKind::App,
            prompt: "best salon booking app".to_owned(),
            market: Market::new("US", "en"),
            asked_at,
            received_at: asked_at + Duration::seconds(41),
            answer: app,
        },
        StoredAnswer {
            source_id: format!("run-{number}-search"),
            engine: "search-overview".to_owned(),
            kind: EngineKind::ModelSearch,
            prompt: "Software für Terminbuchung im Salon".to_owned(),
            market: Market::new("DE", "de"),
            asked_at: asked_at + Duration::minutes(5),
            received_at: asked_at + Duration::minutes(5) + Duration::seconds(12),
            answer: search,
        },
    ]
}

/// A source of answers asked before with the days it keeps, ten a page, that can fail.
pub(super) struct StoredDays {
    answers: Mutex<Vec<StoredAnswer>>,
    failing: AtomicBool,
}

impl StoredDays {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            answers: Mutex::new((0..DAYS).flat_map(day).collect()),
            failing: AtomicBool::new(false),
        })
    }

    /// The answers the source keeps.
    pub(super) fn kept(&self) -> Vec<StoredAnswer> {
        let answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.clone()
    }

    /// The source keeps one more day.
    pub(super) fn learn_day(&self, number: i64) {
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.extend(day(number));
    }

    fn fail(&self, failing: bool) {
        self.failing.store(failing, Ordering::SeqCst);
    }
}

#[async_trait]
impl AnswerHistory for StoredDays {
    async fn list(&self, _: &Call, page: HistoryPage) -> Answer<StoredAnswers> {
        if self.failing.load(Ordering::SeqCst) {
            return Err(CallError::retry(
                "source_down",
                "the source does not answer",
            ));
        }
        let limit = checked_limit(page.limit)?.min(SOURCE_PAGE);
        let answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        let all: &[StoredAnswer] = if page.project == SOURCE_PROJECT {
            &answers
        } else {
            &[]
        };
        let start: usize = match page.cursor.as_deref() {
            None => 0,
            Some(cursor) => cursor
                .strip_prefix("at-")
                .and_then(|place| place.parse().ok())
                .ok_or_else(|| CallError::permanent("unknown_cursor", cursor.to_owned()))?,
        };
        let end = start.saturating_add(limit).min(all.len());
        Ok(StoredAnswers {
            answers: all[start.min(end)..end].to_vec(),
            next: (end < all.len()).then(|| format!("at-{end}")),
        })
    }

    async fn count(&self, _: &Call, _: HistoryCount) -> Answer<u64> {
        let answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(u64::try_from(answers.len()).unwrap_or_default())
    }
}

/// An imported answer as the test reads it: engine, prompt, market, asked at, id.
type Imported = (String, String, String, String, OffsetDateTime, String);

impl Server {
    pub(super) async fn imports(&self) -> Value {
        let (status, listed) = self.send(&self.owner, Method::GET, "/imports", None).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed
    }

    pub(super) async fn start_import(&self) -> Uuid {
        let body = json!({ "plugin": PLUGIN, "sourceProject": format!(" {SOURCE_PROJECT} ") });
        let (status, added) = self
            .send(&self.owner, Method::POST, "/imports", Some(body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{added}");
        let id = added["id"].as_str().and_then(|id| Uuid::parse_str(id).ok());
        id.expect("the id of the import")
    }

    /// A turn of the import, as its job runs it, and how long it waits for the next.
    pub(super) async fn import_turn(&self, import: Uuid) -> std::time::Duration {
        let cx = self.host.context(&VisibilityModule);
        match ImportAnswers.run(&cx, &job(IMPORT, import)).await {
            Err(JobError::NotNow { wait, .. }) => wait,
            Ok(()) => panic!("the turn ended the job"),
            Err(error) => panic!("a turn of the import failed: {error}"),
        }
    }

    /// The imported answers of the project, the earliest first.
    async fn imported(&self) -> Vec<Imported> {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        let engines = engine::Entity::find()
            .all(txn.conn())
            .await
            .expect("engines");
        let prompts = prompt::Entity::find()
            .all(txn.conn())
            .await
            .expect("prompts");
        let rows = answer::Entity::find()
            .filter(answer::Column::Source.eq(AnswerSource::Imported))
            .order_by_asc(answer::Column::AskedAt)
            .all(txn.conn())
            .await
            .expect("answers");
        rows.into_iter()
            .map(|row| {
                let engine = engines.iter().find(|one| one.id == row.engine_id);
                let prompt = prompts.iter().find(|one| one.id == row.prompt_id);
                (
                    engine.map_or_default(|one| one.engine_key.clone()),
                    prompt.map_or_default(|one| one.text.clone()),
                    row.country,
                    row.language,
                    row.asked_at,
                    row.source_ref,
                )
            })
            .collect()
    }

    /// How many rows of a table belong to the imported answers.
    async fn of_imported<E: EntityTrait>(&self, answer_of: E::Column) -> usize {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        let imported = answer::Entity::find()
            .filter(answer::Column::Source.eq(AnswerSource::Imported))
            .all(txn.conn())
            .await
            .expect("answers");
        let ids: Vec<Uuid> = imported.into_iter().map(|row| row.id).collect();
        let rows = E::find()
            .filter(answer_of.is_in(ids))
            .all(txn.conn())
            .await
            .expect("rows");
        rows.len()
    }
}

impl Server {
    /// The engines only imported answers name: key, kind, whether on, plugin.
    async fn imported_engines(&self) -> Vec<(String, Stored, bool, String)> {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        let engines = engine::Entity::find()
            .filter(engine::Column::Imported.eq(true))
            .order_by_asc(engine::Column::EngineKey)
            .all(txn.conn())
            .await
            .expect("engines");
        engines
            .into_iter()
            .map(|one| (one.engine_key, one.kind, one.enabled, one.plugin_id))
            .collect()
    }

    /// The prompts an import brought: text, country, language, whether on.
    async fn imported_prompts(&self) -> Vec<(String, String, String, bool)> {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        let prompts = prompt::Entity::find()
            .filter(prompt::Column::Source.eq(PromptSource::Imported))
            .order_by_asc(prompt::Column::Country)
            .all(txn.conn())
            .await
            .expect("prompts");
        prompts
            .into_iter()
            .map(|one| (one.text, one.country, one.language, one.enabled))
            .collect()
    }
}

/// A server whose project imported the 90 days of the source: the first turn reads ten pages and reads on at once, the
/// second reads to the end and waits an hour.
pub(super) async fn ninety_days_imported() -> (Arc<StoredDays>, Server, Uuid) {
    let source = StoredDays::new();
    let server = server_with_history(source.clone()).await;
    let listed = server.imports().await;
    assert_eq!(
        listed["sources"],
        json!([{ "plugin": PLUGIN, "title": PLUGIN }]),
        "a source whose manifest is not at hand is named by its id"
    );
    assert_eq!(listed["imports"], json!([]));
    let import = server.start_import().await;
    assert_eq!(server.queued(IMPORT.as_str()), [import]);
    let wait = server.import_turn(import).await;
    assert_eq!(
        wait,
        std::time::Duration::ZERO,
        "a turn reads ten pages, and the next turn reads on at once"
    );
    assert_eq!(server.imported().await.len(), 100);
    let wait = server.import_turn(import).await;
    assert_eq!(
        wait,
        std::time::Duration::from_secs(3_600),
        "read to its end, the source is read again in an hour"
    );
    (source, server, import)
}

#[tokio::test]
async fn ninety_days_of_stored_answers_come_in_with_their_engine_prompt_market_and_time() {
    let (_, server, _) = ninety_days_imported().await;
    let imported = server.imported().await;
    assert_eq!(imported.len(), 180);
    let first = &imported[0];
    let expected = (
        "chat-app".to_owned(),
        "Best salon booking app".to_owned(),
        "US".to_owned(),
        "en".to_owned(),
        first_day(),
        format!("{PLUGIN}:run-0-app"),
    );
    assert_eq!(
        first, &expected,
        "an answer joins the prompt the project keeps with its words"
    );
    let last = &imported[179];
    let last = (
        last.0.as_str(),
        last.1.as_str(),
        last.2.as_str(),
        last.3.as_str(),
        last.4,
    );
    let ninetieth = first_day() + Duration::days(DAYS - 1) + Duration::minutes(5);
    let expected = (
        "search-overview",
        "Software für Terminbuchung im Salon",
        "DE",
        "de",
        ninetieth,
    );
    assert_eq!(last, expected);
    let days: std::collections::BTreeSet<time::Date> =
        imported.iter().map(|one| one.4.date()).collect();
    assert_eq!(days.len(), 90);
    let citations = server.of_imported::<citation::Entity>(citation::Column::AnswerId);
    assert_eq!(citations.await, 180);
    let searches = server.of_imported::<answer_search::Entity>(answer_search::Column::AnswerId);
    assert_eq!(searches.await, 90);
    let readings = server.of_imported::<rebuild::Entity>(rebuild::Column::AnswerId);
    assert_eq!(
        readings.await,
        180,
        "each imported answer is read as a sampled one is"
    );

    let engines = server.imported_engines().await;
    let expected = [
        ("chat-app".to_owned(), Stored::App, false, PLUGIN.to_owned()),
        (
            "search-overview".to_owned(),
            Stored::ModelSearch,
            false,
            PLUGIN.to_owned(),
        ),
    ];
    assert_eq!(
        engines, expected,
        "an engine only imported answers name is off and never asked"
    );
    let prompts = server.imported_prompts().await;
    let expected = [(
        "Software für Terminbuchung im Salon".to_owned(),
        "DE".to_owned(),
        "de".to_owned(),
        false,
    )];
    assert_eq!(
        prompts, expected,
        "a new prompt comes in off, so importing asks nothing paid"
    );
    let listed = server.imports().await;
    assert_eq!(listed["imports"][0]["imported"], 180);
    assert_eq!(listed["imports"][0]["sourceProject"], SOURCE_PROJECT);
    assert_eq!(listed["imports"][0]["failure"], Value::Null);
    assert!(listed["imports"][0]["readAt"].is_string(), "{listed}");
}

#[tokio::test]
async fn ninety_days_of_stored_answers_are_imported_once_and_again_with_no_repeat() {
    let (source, server, import) = ninety_days_imported().await;
    server.host.clock().advance(Duration::hours(1));
    let wait = server.import_turn(import).await;
    assert_eq!(wait, std::time::Duration::from_secs(3_600));
    let again = server.imported().await.len();
    assert_eq!(again, 180, "reading the source again repeats no answer");

    source.learn_day(DAYS);
    server.host.clock().advance(Duration::hours(1));
    server.import_turn(import).await;
    let imported = server.imported().await;
    assert_eq!(imported.len(), 182, "the next read keeps the new day");
    let refs: std::collections::BTreeSet<&str> =
        imported.iter().map(|one| one.5.as_str()).collect();
    assert_eq!(refs.len(), 182, "no answer is kept twice");
    assert_eq!(server.imports().await["imports"][0]["imported"], 182);

    let (status, read) = server
        .send(&server.owner, Method::GET, "/status", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{read}");
    let routes = read["routes"].as_array().cloned().unwrap_or_default();
    let shown = |name: &str| routes.iter().any(|one| one["route"] == name);
    assert!(
        !shown("chat-app") && !shown("search-overview"),
        "the route status shows the engines the project asks, not those only imported answers name: {read}"
    );
}

#[tokio::test]
async fn an_import_names_a_source_of_the_workspace_once_and_stops_with_its_answers_kept() {
    let server = server_with_history(StoredDays::new()).await;
    let cases = [
        (
            json!({ "plugin": "ever.history.elsewhere", "sourceProject": SOURCE_PROJECT }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({ "plugin": PLUGIN, "sourceProject": "   " }),
            StatusCode::BAD_REQUEST,
        ),
    ];
    for (body, expected) in cases {
        let (status, refused) = server
            .send(&server.owner, Method::POST, "/imports", Some(body))
            .await;
        assert_eq!(status, expected, "{refused}");
    }
    let import = server.start_import().await;
    let again = json!({ "plugin": PLUGIN, "sourceProject": SOURCE_PROJECT });
    let (status, refused) = server
        .send(&server.owner, Method::POST, "/imports", Some(again))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");

    server.import_turn(import).await;
    server.import_turn(import).await;
    let path = format!("/imports/{}", Uuid::nil());
    let (status, _) = server
        .send(&server.owner, Method::DELETE, &path, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let path = format!("/imports/{import}");
    let (status, _) = server
        .send(&server.owner, Method::DELETE, &path, None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(server.imports().await["imports"], json!([]));
    assert_eq!(
        server.imported().await.len(),
        180,
        "the answers it brought stay"
    );
    let cx = server.host.context(&VisibilityModule);
    let ended = ImportAnswers.run(&cx, &job(IMPORT, import)).await;
    assert!(ended.is_ok(), "the job of a stopped import ends: {ended:?}");
}

#[tokio::test]
async fn a_failing_source_is_read_again_in_an_hour_from_where_it_stood() {
    let source = StoredDays::new();
    let server = server_with_history(source.clone()).await;
    let import = server.start_import().await;
    source.fail(true);
    let wait = server.import_turn(import).await;
    assert_eq!(wait, std::time::Duration::from_secs(3_600));
    let listed = server.imports().await;
    assert_eq!(listed["imports"][0]["failure"], "source_down");
    assert!(listed["imports"][0]["failedAt"].is_string(), "{listed}");
    assert_eq!(listed["imports"][0]["imported"], 0);

    source.fail(false);
    server.host.clock().advance(Duration::hours(1));
    server.import_turn(import).await;
    server.import_turn(import).await;
    let listed = server.imports().await;
    assert_eq!(listed["imports"][0]["failure"], Value::Null);
    assert_eq!(listed["imports"][0]["imported"], 180);
}
