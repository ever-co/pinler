// SPDX-License-Identifier: Apache-2.0
//! A project with 50,000 runs: each of its figures within two seconds, also for ten readers at once while a thousand
//! more runs complete, and none of them sees a run with a part of its answers.
//!
//! The runs are the 2,000 made-up ones, copied in the database with the rows their figures count. A busy machine can
//! slow down one reading, so of a few readings the quickest counts, and of many the middle one. A machine that builds
//! other programs meanwhile slows down all of them, so the time of a count that never changes stretches the limit.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ever_pinler_core::span::Span;
use ever_pinler_research_data_api::{AnswerScope, CitedPagesAsked, RankSpansAsked, ResearchData};
use ever_pinler_test_utils::call_in;
use sea_orm::ConnectionTrait as _;
use tokio::task::JoinSet;

use super::super::keep;
use super::*;

const LIMIT: Duration = Duration::from_secs(2);
/// What the database of a calm machine takes at most for [`YARDSTICK`].
const CALM: Duration = Duration::from_millis(200);
const YARDSTICK: &str = "SELECT count(*) FROM generate_series(1, 1000000)";
/// How much slower than a calm machine this one may be. A slower one is broken, and its times say nothing.
const MOST_SLOWER: f64 = 10.0;
/// How often each of the 2,000 runs is copied: with themselves they are 50,000.
const COPIES: i32 = 24;
const READERS: usize = 10;
/// How many runs complete while the readers read: a hundred at a time, by ten workers.
const COMPLETING: usize = 1_000;
const AT_A_TIME: usize = 100;
const WORKERS: usize = 10;
/// The supplier of the runs that complete meanwhile, so its answers can be counted alone.
const SUPPLIER: &str = "speed-check";

/// Copies every row of a table. A copy gets the ids the copies of its run and its answer get as well, and is some
/// minutes older than the row it comes from.
fn copies_of(table: &str, ids: &[&str], times: &[&str], more: &[&str]) -> String {
    let ids = ids.iter();
    let ids = ids.map(|name| format!("'{name}', md5(one.{name}::text || n)::uuid"));
    let times = times.iter();
    let times = times.map(|name| format!("'{name}', one.{name} - n * interval '1 minute'"));
    let more = more.iter().map(|one| (*one).to_owned());
    let changed: Vec<String> = ids.chain(times).chain(more).collect();
    format!(
        "INSERT INTO {table} SELECT copy.* FROM {table} AS one \
         CROSS JOIN generate_series(1, {COPIES}) AS n \
         CROSS JOIN LATERAL jsonb_populate_record(one, jsonb_build_object({})) AS copy",
        changed.join(", ")
    )
}

fn statements() -> Vec<String> {
    let key = "'capture_key', one.capture_key || n";
    let place = "'answers_order', one.answers_order + n * 2000";
    let of_run = ["run_created_at", "measured_at", "captured_at"];
    vec![
        copies_of(
            "research_runs",
            &["id"],
            &["created_at", "completed_at"],
            &[place],
        ),
        copies_of("research_answers", &["id", "run_id"], &of_run, &[key]),
        copies_of(
            "research_answer_sources",
            &["id", "run_id", "answer_id"],
            &[],
            &[],
        ),
        copies_of(
            "research_citations",
            &["id", "run_id", "answer_id"],
            &[],
            &[],
        ),
        copies_of("research_rank_points", &["id", "run_id"], &of_run, &[key]),
        copies_of(
            "research_authority_readings",
            &["id", "run_id"],
            &["measured_at"],
            &[],
        ),
        "UPDATE research_answer_counters SET runs = 50000".to_owned(),
        "ANALYZE research_runs, research_answers, research_answer_sources, research_citations, \
         research_rank_points, research_authority_readings"
            .to_owned(),
    ]
}

impl Recorded {
    /// One project with all of the 2,000 made-up runs and their copies.
    async fn crowded() -> (Self, Uuid) {
        let place = Self::new().await;
        let mut only = None;
        for mut step in recorded("seeded-2000-runs") {
            if let Some(first) = step["projects"].get(0) {
                only = Some(id(&first["id"]));
            }
            for run in step["runs"].as_array_mut().into_iter().flatten() {
                run["projectId"] = json!(only);
            }
            if !place.stored(&step).await {
                break;
            }
        }
        let project = only.expect("a project");
        place.figures(project, DOMAIN, 30).await;
        let owner = place.database.owner().await;
        let txn = owner.txn().await.expect("a transaction");
        for statement in statements() {
            let done = txn.conn().execute_unprepared(&statement).await;
            done.unwrap_or_else(|error| panic!("{statement}: {error}"));
        }
        txn.commit().await.expect("the copies are kept");
        (place, project)
    }

    /// Two seconds on a calm machine, and longer by as much as the database is slower right now.
    async fn limit(&self) -> Duration {
        let owner = self.database.owner().await;
        let txn = owner.txn().await.expect("a transaction");
        let mut quickest = Duration::MAX;
        for _ in 0..3 {
            let began = Instant::now();
            let counted = txn.conn().execute_unprepared(YARDSTICK).await;
            counted.expect("a count");
            quickest = quickest.min(began.elapsed());
        }
        let slower = (quickest.as_secs_f64() / CALM.as_secs_f64()).max(1.0);
        assert!(slower <= MOST_SLOWER, "the count took {quickest:?}");
        LIMIT.mul_f64(slower)
    }

    async fn page(&self, project: Uuid, page: &str) -> Value {
        let input = json!({ "tenant": TENANT, "projectId": project });
        let (status, answer) = self.reads(&input, page).await;
        assert_eq!(status, StatusCode::OK, "{page}: {answer}");
        answer
    }

    /// Keeps a run that found two answers and one check without an answer, with its rows, as the job of a run does.
    async fn complete(&self, project: Uuid, number: usize) {
        let finding = |kind: &str, place: usize| {
            let receipt = format!("speed-{number}-{place}");
            let details = json!({ "prompt": "Tea", "supplierSearchId": receipt, "status": "no answer returned" });
            json!({ "kind": kind, "label": "Tea", "value": "An answer about tea.", "details": details })
        };
        let run = run_of(
            self.workspace(TENANT),
            &json!({
                "id": Uuid::from_u128(0x5eed_0000 + number as u128),
                "projectId": project,
                "providerId": SUPPLIER,
                "capability": "answers",
                "input": { "prompt": "Tea" },
                "series": "speed",
                "status": "completed",
                "observations": [
                    finding("answer", 0),
                    finding("answer", 1),
                    finding("answer-availability", 2),
                ],
                "createdAt": "2026-06-15T11:00:00Z",
                "completedAt": "2026-06-15T11:01:00Z",
            }),
        );
        let txn = self.txn().await;
        let row = run::ActiveModel::from(run.clone()).reset_all();
        let kept = run::Entity::insert(row).exec_without_returning(txn.conn());
        kept.await.expect("a run is stored");
        let kept = keep(&self.context(), &txn, DOMAIN, &[run]).await;
        kept.expect("its rows are stored");
        txn.commit().await.expect("the run is kept");
    }
}

/// How many answers and how many checks without one the runs that complete meanwhile have, as a dashboard says it.
fn answers_of_new(dashboard: &Value) -> (i64, i64) {
    let coverage = dashboard["answerCoverage"].as_array().expect("coverage");
    let rows = coverage.iter().filter(|row| row["providerId"] == SUPPLIER);
    let count = |value: &Value| value.as_i64().expect("a number");
    rows.fold((0, 0), |(answers, without), row| {
        let (more, more_without) = (count(&row["samples"]), count(&row["noAnswer"]));
        (answers + more, without + more_without)
    })
}

async fn within_the_limit(place: &Recorded, name: &str, asked: impl AsyncFn()) {
    let limit = place.limit().await;
    let mut quickest = Duration::MAX;
    for _ in 0..3 {
        let began = Instant::now();
        asked().await;
        quickest = quickest.min(began.elapsed());
    }
    println!("{name}: {quickest:?} of {limit:?}");
    assert!(quickest < limit, "{name} took {quickest:?} of {limit:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fifty_thousand_runs_answer_within_two_seconds_while_more_complete() {
    let (place, project) = Recorded::crowded().await;
    let runs = place.page(project, "dashboard?days=365").await;
    let counted = &runs["runCounts"];
    let counted = ["queued", "running", "completed", "failed"]
        .iter()
        .map(|status| counted[status].as_i64().expect("a count"));
    assert!(counted.sum::<i64>() > 40_000, "{}", runs["runCounts"]);

    let windows =
        "baselineFrom=2025-10-18&baselineTo=2026-02-14&currentFrom=2026-02-15&currentTo=2026-06-15";
    for page in [
        "dashboard?days=30".to_owned(),
        "dashboard?days=90".to_owned(),
        "dashboard?days=365".to_owned(),
        format!("answer-cohorts?{windows}"),
        "runs".to_owned(),
        "runs?status=completed&limit=100&offset=20000".to_owned(),
    ] {
        within_the_limit(&place, &page, async || {
            place.page(project, &page).await;
        })
        .await;
    }
    readings_of_other_modules(&place, project).await;
    readers_beside_runs_that_complete(place, project).await;
}

/// What the other modules count from the same rows.
async fn readings_of_other_modules(place: &Recorded, project: Uuid) {
    let data = place.host.service::<dyn ResearchData>(&ResearchModule);
    let call = call_in(place.workspace(TENANT));
    let project = ProjectId(project);
    within_the_limit(place, "cited sites", async || {
        let sites = data.cited_sites(&call, project).await;
        assert_ne!(sites.expect("an answer").expect("sites").len(), 0);
    })
    .await;
    within_the_limit(place, "cited pages", async || {
        let asked = CitedPagesAsked {
            project,
            days: 365,
            owner: None,
            competitor_sites: vec!["rival-a.example".to_owned()],
            limit: 25,
            offset: 0,
            page_id: None,
        };
        let pages = data.cited_pages(&call, asked).await;
        assert!(pages.expect("an answer").expect("pages").total > 0);
    })
    .await;
    within_the_limit(place, "answers by what they cite", async || {
        let scope = AnswerScope {
            project,
            domain: DOMAIN.to_owned(),
        };
        let counts = data.bucket_counts(&call, vec![scope]).await;
        assert_ne!(counts.expect("an answer").len(), 0);
    })
    .await;
    within_the_limit(place, "positions of keywords", async || {
        let month = time::Duration::days(30);
        let spans = vec![
            Span::new(RECORDED - month - month, RECORDED - month),
            Span::new(RECORDED - month, RECORDED),
        ];
        let asked = RankSpansAsked {
            projects: vec![project],
            spans,
        };
        let ranks = data.rank_spans(&call, asked).await;
        assert_eq!(ranks.expect("an answer").len(), 1);
    })
    .await;
}

async fn readers_beside_runs_that_complete(place: Recorded, project: Uuid) {
    let limit = place.limit().await;
    let place = Arc::new(place);
    let is_over = Arc::new(AtomicBool::new(false));
    let mut readers = JoinSet::new();
    for _ in 0..READERS {
        let (place, is_over) = (place.clone(), is_over.clone());
        readers.spawn(async move {
            let mut taken = Vec::new();
            while !is_over.load(Ordering::Relaxed) {
                let began = Instant::now();
                let figures = place.page(project, "dashboard?days=30").await;
                taken.push(began.elapsed());
                let (answers, without) = answers_of_new(&figures);
                assert_eq!(answers, 2 * without, "half a run is counted");
            }
            taken
        });
    }
    for from in (0..COMPLETING).step_by(AT_A_TIME) {
        let mut workers = JoinSet::new();
        for worker in 0..WORKERS {
            let place = place.clone();
            let mine = (from + worker..from + AT_A_TIME).step_by(WORKERS);
            workers.spawn(async move {
                for number in mine {
                    place.complete(project, number).await;
                }
            });
        }
        workers.join_all().await;
        let figures = place.page(project, "dashboard?days=30").await;
        let expected = i64::try_from(from + AT_A_TIME).expect("a number");
        assert_eq!(
            answers_of_new(&figures).1,
            expected,
            "a completed run is in the next answer"
        );
    }
    is_over.store(true, Ordering::Relaxed);
    let mut taken: Vec<Duration> = readers.join_all().await.into_iter().flatten().collect();
    taken.sort();
    let middle = taken[taken.len() / 2];
    assert!(
        middle < limit,
        "of {} readings half took over {middle:?}, the limit is {limit:?}",
        taken.len()
    );
}
