// SPDX-License-Identifier: Apache-2.0
//! How long answers are kept: all of them until an owner chooses months. The owner is told two weeks before any leave,
//! the export still holds them then, and on their day they go while the figures of their days stay.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use ever_pinler_core::clock::Clock as _;
use ever_pinler_core::id::SystemIds;
use ever_pinler_events::Actor;
use ever_pinler_jobs::{JobError, JobHandler as _};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::QueryOrder as _;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::{Date, Duration, OffsetDateTime};

use super::deletion::{an_owner_alone, has_no_tool_and_no_demo, reached_by};
use super::imports::{DAYS, StoredDays, first_day, ninety_days_imported};
use super::notices::told;
use super::sampling::job;
use super::{Server, server, the_brand};
use crate::VisibilityModule;
use crate::domain::caps::day_of;
use crate::domain::cited_page::{PageText, Reading};
use crate::domain::days::{CompanyDay, Counts, Pair, PairDay};
use crate::domain::retention::Leaving;
use crate::events::AnswersLeaving;
use crate::retiring::{RETIRE, RemoveOldAnswers};
use crate::store::days::{Writing, mark_stale, write};
use crate::store::pages::{DuePage, keep};
use crate::store::retention::{close_days, count_removed, remove_some, tell};
use crate::tables::answers::{answer, citation, page};
use crate::tables::days::{day_company, day_pair, day_read};
use crate::tables::judged::verdict;

impl Server {
    /// The daily turn, as its job runs it: how long the job waits for its next one, none when it ended.
    async fn retire_turn(&self) -> Option<std::time::Duration> {
        let cx = self.host.context(&VisibilityModule);
        match RemoveOldAnswers.run(&cx, &job(RETIRE, self.project)).await {
            Ok(()) => None,
            Err(JobError::NotNow { wait, .. }) => Some(wait),
            Err(error) => panic!("a turn of the removal failed: {error}"),
        }
    }

    async fn settings(&self) -> Value {
        let (status, view) = self.send(&self.owner, Method::GET, "/settings", None).await;
        assert_eq!(status, StatusCode::OK, "{view}");
        view
    }

    async fn keep_months(&self, months: Value) -> (StatusCode, Value) {
        let body = json!({ "retentionMonths": months });
        self.send(&self.owner, Method::PUT, "/settings", Some(body))
            .await
    }

    /// The turns of the removal on its day: it closes the days, and then removes. How many answers went.
    async fn removed(&self) -> usize {
        let before = self.asked().await.len();
        for _ in 0..3 {
            self.retire_turn().await;
        }
        before - self.asked().await.len()
    }

    /// The answers of each day, as the day tables hold them, and the answers naming each company on it.
    pub(super) async fn stored_figures(
        &self,
    ) -> (BTreeMap<Date, i32>, BTreeMap<(Date, Uuid), i32>) {
        let txn = self.txn().await;
        let mut answered = BTreeMap::new();
        for row in day_pair::Entity::find()
            .all(txn.conn())
            .await
            .expect("pairs")
        {
            *answered.entry(row.day).or_default() += row.answered;
        }
        let mut named = BTreeMap::new();
        let rows = day_company::Entity::find().all(txn.conn()).await;
        for row in rows.expect("companies") {
            *named.entry((row.day, row.company_id)).or_default() += row.named;
        }
        (answered, named)
    }

    /// When each stored answer was asked.
    async fn asked(&self) -> Vec<OffsetDateTime> {
        let txn = self.txn().await;
        let found = answer::Entity::find().all(txn.conn()).await;
        found
            .expect("answers")
            .into_iter()
            .map(|one| one.asked_at)
            .collect()
    }

    /// Adds a competitor and gives its id.
    pub(super) async fn competitor(&self, name: &str) -> Uuid {
        let body = json!({ "name": name });
        let (status, saved) = self
            .send(&self.owner, Method::POST, "/companies", Some(body))
            .await;
        assert!(status.is_success(), "{saved}");
        let id = saved["id"].as_str().and_then(|id| id.parse().ok());
        id.expect("the id of the competitor")
    }

    /// The oldest answers leave, as a batch of the removal takes them.
    async fn lose(&self, most: u64) {
        let txn = self.txn().await;
        let through = day_of(TEST_NOW) - Duration::days(60);
        let gone = remove_some(&txn, self.project, through, most).await;
        let gone = gone.expect("removed").expect("some left");
        assert_eq!(gone.0, most);
        let counted = count_removed(&txn, self.project, gone, TEST_NOW).await;
        counted.expect("counted");
        txn.commit().await.expect("committed");
    }

    /// The figures of the days up to one.
    async fn figures_through(
        &self,
        through: &str,
    ) -> (BTreeMap<Date, i32>, BTreeMap<(Date, Uuid), i32>) {
        let (mut answered, mut named) = self.stored_figures().await;
        answered.retain(|day, _| day.to_string().as_str() <= through);
        named.retain(|(day, _), _| day.to_string().as_str() <= through);
        (answered, named)
    }

    /// The pages the stored answers cite, and those whose text is kept, by their keys.
    async fn cited_and_kept(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        let txn = self.txn().await;
        let cited = citation::Entity::find().all(txn.conn()).await;
        let cited = cited.expect("citations").into_iter();
        let kept = page::Entity::find().all(txn.conn()).await;
        let kept = kept.expect("pages").into_iter();
        (
            cited.map(|one| one.page_key).collect(),
            kept.map(|one| one.page_key).collect(),
        )
    }

    /// Keeps the text of every page the stored answers cite, as the reading of the pages does.
    pub(super) async fn read_every_page(&self) {
        let (cited, _) = self.cited_and_kept().await;
        let txn = self.txn().await;
        for page_key in cited {
            let page = DuePage {
                project_id: self.project,
                url: format!("https://{page_key}"),
                page_key,
            };
            let says = PageText {
                text: "Acme Booking leads the list.".to_owned(),
                published_at: None,
                author: None,
            };
            let now = self.host.clock().now();
            keep(&txn, &SystemIds, &page, Reading::Read(says), now)
                .await
                .expect("kept");
        }
        txn.commit().await.expect("committed");
    }

    async fn export_lines(&self) -> usize {
        let (mut lines, mut next) = (0, Value::Null);
        loop {
            let page = next.as_str().map_or_else(
                || "/export?limit=50".to_owned(),
                |cursor| format!("/export?limit=50&cursor={cursor}"),
            );
            let (status, read) = self.send(&self.owner, Method::GET, &page, None).await;
            assert_eq!(status, StatusCode::OK, "{read}");
            lines += read["lines"].as_array().map_or(0, Vec::len);
            next = read["next"].clone();
            if next.is_null() {
                return lines;
            }
        }
    }
}

#[tokio::test]
async fn answers_leave_after_two_weeks_notice_and_their_figures_stay() {
    let (_, server, _) = ninety_days_imported().await;
    server.brand_company(the_brand()).await;
    server.read_and_counted().await;
    let before = server.stored_figures().await;
    let all = server.asked().await;
    let first = all.iter().min().copied().map(day_of).expect("an answer");

    assert!(
        server.retire_turn().await.is_some(),
        "it looks again tomorrow"
    );
    assert_eq!(server.settings().await["leaving"], Value::Null);
    let (status, saved) = server.keep_months(json!(1)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["retentionMonths"], json!(1));
    assert_eq!(saved["chosen"], json!(true));
    let notice = saved["leaving"].clone();
    let on = day_of(TEST_NOW) + Duration::weeks(2) + Duration::DAY;
    assert_eq!(notice["on"], json!(on.to_string()), "told at once");
    assert!(server.retire_turn().await.is_some());
    assert_eq!(server.settings().await["leaving"], notice);
    let leaving = notice["answers"]
        .as_u64()
        .and_then(|count| usize::try_from(count).ok());
    let leaving = leaving.expect("a count");
    assert!(leaving > 0 && leaving < all.len(), "{notice}");
    let events = told::<AnswersLeaving>(&server);
    assert_eq!(events.len(), 1);
    assert_eq!(json!(events[0].through), notice["through"]);
    assert_eq!(
        usize::try_from(events[0].answers).unwrap_or_default(),
        leaving
    );

    server.host.clock().advance(Duration::weeks(2));
    assert!(server.retire_turn().await.is_some());
    assert_eq!(
        server.export_lines().await,
        all.len(),
        "the export holds them"
    );

    server.host.clock().advance(Duration::days(1));
    assert!(server.retire_turn().await.is_some(), "the days close first");
    assert_eq!(server.asked().await.len(), all.len());
    assert!(server.retire_turn().await.is_some());
    let kept = server.asked().await;
    assert_eq!(kept.len(), all.len() - leaving);
    let through = notice["through"].as_str().unwrap_or_default().to_owned();
    assert!(
        kept.iter()
            .all(|asked| day_of(*asked).to_string() > through)
    );
    assert!(first.to_string() <= through);
    let settings = server.settings().await;
    assert_eq!(settings["removedThrough"], json!(through));
    assert_eq!(settings["leaving"], Value::Null);
    let txn = server.txn().await;
    let verdicts = verdict::Entity::find().count(txn.conn()).await;
    let of_kept = verdicts.expect("verdicts");
    assert!(of_kept > 0, "the kept answers keep their verdicts");
    let links = citation::Entity::find().count(txn.conn()).await;
    assert!(links.expect("links") > 0);
    drop(txn);

    let txn = server.txn().await;
    mark_stale(&txn, &SystemIds, server.project, [first], TEST_NOW)
        .await
        .expect("marked");
    txn.commit().await.expect("committed");
    while server.count_turn().await {}
    assert_eq!(
        server.stored_figures().await,
        before,
        "a closed day keeps its figures"
    );
    assert_eq!(server.export_lines().await, kept.len());

    let entries = server.host.audit();
    let entries: Vec<_> = entries
        .iter()
        .map(|one| {
            (
                one.entry_type.as_str(),
                one.actor,
                Value::Object(one.details.clone()),
            )
        })
        .collect();
    let chose = json!({ "from": "everything", "to": "1" });
    let removed = json!({ "through": through, "answers": leaving });
    let expected = [
        (
            "visibility.retention.changed",
            Actor::of(&server.owner),
            chose,
        ),
        ("visibility.answers.removed", Actor::Platform, removed),
    ];
    assert_eq!(entries, expected);
}

#[tokio::test]
async fn the_text_of_a_page_goes_with_the_last_answer_that_cites_it() {
    let (_, server, _) = ninety_days_imported().await;
    let txn = server.txn().await;
    let oldest = answer::Entity::find()
        .order_by_asc(answer::Column::AskedAt)
        .one(txn.conn())
        .await;
    let oldest = oldest.expect("answers").expect("an answer");
    let only = "old.example.com/only-this-answer";
    let moved = citation::Entity::update_many()
        .col_expr(citation::Column::PageKey, Expr::value(only))
        .filter(citation::Column::AnswerId.eq(oldest.id))
        .exec(txn.conn())
        .await;
    assert!(moved.expect("cited").rows_affected > 0);
    txn.commit().await.expect("committed");
    server.read_every_page().await;
    let (cited, kept) = server.cited_and_kept().await;
    assert_eq!(kept, cited);
    assert!(kept.contains(only) && kept.len() > 1, "{kept:?}");

    server.brand_company(the_brand()).await;
    server.read_and_counted().await;
    let (status, _) = server.keep_months(json!(1)).await;
    assert_eq!(status, StatusCode::OK);
    server.host.clock().advance(Duration::days(15));
    assert!(server.removed().await > 0);
    let (cited, kept) = server.cited_and_kept().await;
    assert!(!cited.is_empty(), "some answers stay");
    assert!(!kept.contains(only), "{kept:?}");
    assert_eq!(kept, cited, "a page a kept answer cites stays");
}

#[tokio::test]
async fn a_project_keeps_everything_until_an_owner_chooses_months() {
    let (_, server, _) = ninety_days_imported().await;
    let mut brand = the_brand();
    server.brand_company(brand.clone()).await;
    server.read_and_counted().await;
    let all = server.asked().await.len();
    let nothing = json!({ "retentionMonths": null, "chosen": false, "removedThrough": null, "leaving": null });
    assert_eq!(server.settings().await, nothing);
    for _ in 0..3 {
        server.host.clock().advance(Duration::days(500));
        assert_eq!(server.removed().await, 0);
    }
    assert_eq!(server.settings().await, nothing);
    assert_eq!(told::<AnswersLeaving>(&server), []);
    assert_eq!(server.export_lines().await, all);

    // The brand is written by any member, so it carries no months any more.
    brand["retentionMonths"] = json!(1);
    let brand = server.send(&server.owner, Method::PUT, "/brand", Some(brand));
    assert_eq!(brand.await.0, StatusCode::BAD_REQUEST);

    for wrong in [0, -1, 1_201] {
        let (status, refused) = server.keep_months(json!(wrong)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refused["code"], json!("invalid_retention"));
        let path = format!("/settings/leaving?months={wrong}");
        let (status, _) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    for (months, kept) in [(json!(1_200), json!(1_200)), (Value::Null, Value::Null)] {
        let (status, saved) = server.keep_months(months).await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        assert_eq!(
            (&saved["retentionMonths"], &saved["chosen"]),
            (&kept, &json!(true))
        );
    }
}

#[tokio::test]
async fn only_an_owner_chooses_how_long_answers_are_kept() {
    let server = server().await;
    let path = format!("/v1/projects/{}/visibility/settings", server.project);
    let request = || {
        let request = Request::put(&path)
            .header("content-type", "application/json")
            .body(Body::from(r#"{"retentionMonths":13}"#));
        request.expect("a request")
    };
    assert_eq!(reached_by(&server, request).await, an_owner_alone(200));
    has_no_tool_and_no_demo("/v1/projects/{id}/visibility/settings", "put");
}

#[tokio::test]
async fn an_owner_sees_which_answers_would_leave_before_choosing() {
    let (_, server, _) = ninety_days_imported().await;
    let preview = async |months: u32| {
        let path = format!("/settings/leaving?months={months}");
        let (status, seen) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{seen}");
        seen["leaving"].clone()
    };
    let seen = preview(1).await;
    assert!(
        seen["answers"].as_u64().is_some_and(|count| count > 0),
        "{seen}"
    );
    assert_eq!(
        preview(1_200).await,
        Value::Null,
        "the months cover every answer"
    );
    let settings = server.settings().await;
    assert_eq!(settings["chosen"], json!(false), "looking chooses nothing");
    assert_eq!(told::<AnswersLeaving>(&server), []);
    let (_, saved) = server.keep_months(json!(1)).await;
    assert_eq!(saved["leaving"], seen, "what was shown is what leaves");
}

#[tokio::test]
async fn a_time_chosen_again_is_told_for_two_whole_weeks_again_on_every_page() {
    let (_, server, _) = ninety_days_imported().await;
    server.keep_months(json!(1)).await;
    let (status, paused) = server
        .send(&server.owner, Method::POST, "/pause", None)
        .await;
    assert!(status.is_success(), "{paused}");
    let settings = server.settings().await;
    assert_eq!(server.read_status().await["leaving"], settings["leaving"]);

    server.host.clock().advance(Duration::days(10));
    let (_, kept) = server.keep_months(Value::Null).await;
    assert_eq!(kept["leaving"], Value::Null);
    assert_eq!(server.read_status().await["leaving"], Value::Null);
    server.host.clock().advance(Duration::days(4));
    let (_, again) = server.keep_months(json!(1)).await;
    let on = day_of(TEST_NOW) + Duration::days(14) + Duration::days(15);
    assert_eq!(again["leaving"]["on"], json!(on.to_string()));
    server.host.clock().advance(Duration::days(14));
    assert_eq!(
        server.removed().await,
        0,
        "the day of the first notice is over, that of the second is not"
    );
}

#[tokio::test]
async fn answers_leave_only_once_each_of_them_is_read() {
    let (_, server, _) = ninety_days_imported().await;
    server.brand_company(the_brand()).await;
    while server.count_turn().await {}
    server.keep_months(json!(1)).await;
    server.host.clock().advance(Duration::days(15));
    let wait = server.retire_turn().await;
    assert_eq!(wait, Some(std::time::Duration::from_secs(3_600)));
    assert_eq!(server.removed().await, 0, "no answer was read yet");
    assert_eq!(server.settings().await["removedThrough"], Value::Null);
    server.read_and_counted().await;
    assert!(server.removed().await > 0);
    let through = server.settings().await["removedThrough"].clone();
    let through = through.as_str().unwrap_or_default().to_owned();
    let (_, named) = server.stored_figures().await;
    let of_closed = named
        .iter()
        .filter(|((day, _), _)| day.to_string() <= through);
    assert!(
        of_closed.map(|(_, named)| named).sum::<i32>() > 0,
        "the closed days say whom their answers named"
    );
}

#[tokio::test]
async fn a_removal_an_owner_stops_opens_the_days_whose_answers_stay() {
    let (_, server, _) = ninety_days_imported().await;
    server.brand_company(the_brand()).await;
    server.read_and_counted().await;
    let all = server.asked().await.len();
    let first = day_of(first_day());
    let closed = async || {
        server.keep_months(json!(1)).await;
        server.host.clock().advance(Duration::days(15));
        server.retire_turn().await;
        server.settings().await["removedThrough"].clone()
    };
    assert_ne!(
        closed().await,
        Value::Null,
        "the days closed, and nothing left yet"
    );
    let (_, kept) = server.keep_months(Value::Null).await;
    assert_eq!(
        kept["removedThrough"],
        Value::Null,
        "every answer is still there"
    );
    assert_eq!(
        (server.removed().await, server.asked().await.len()),
        (0, all)
    );

    // Stopped while it runs: what is gone stays gone, and its days stay closed, also the one that lost only some.
    closed().await;
    let next = first + Duration::DAY;
    server.lose(3).await;
    let (_, kept) = server.keep_months(Value::Null).await;
    assert_eq!(kept["removedThrough"], json!(next.to_string()));
    server.retire_turn().await;
    assert_eq!(server.asked().await.len(), all - 3);
    assert_eq!(
        server.settings().await["removedThrough"],
        kept["removedThrough"]
    );

    // A later removal that ends on that same day is stopped as well, before it took anything.
    let txn = server.txn().await;
    let leaving = Leaving {
        through: next,
        on: day_of(TEST_NOW) + Duration::days(60),
    };
    tell(&txn, &SystemIds, server.project, Some(leaving), TEST_NOW)
        .await
        .expect("told");
    txn.commit().await.expect("committed");
    server.keep_months(json!(1_200)).await;
    assert_eq!(
        server.settings().await["removedThrough"],
        kept["removedThrough"],
        "a day that lost some of its answers never opens again"
    );
}

#[tokio::test]
async fn a_company_added_later_leaves_a_day_that_lost_some_answers_as_it_was() {
    let (_, server, _) = ninety_days_imported().await;
    server.brand_company(the_brand()).await;
    server.read_and_counted().await;
    let (answered, named) = server.stored_figures().await;
    server.keep_months(json!(1)).await;
    server.host.clock().advance(Duration::days(15));
    server.retire_turn().await;
    server.lose(3).await;
    server.keep_months(Value::Null).await;

    let added = server.competitor("Birch Studio").await;
    assert!(
        !server.rebuilds().await.is_empty(),
        "every answer is read for the company"
    );
    server.read_and_counted().await;
    let (answered_now, named_now) = server.stored_figures().await;
    assert_eq!(answered_now, answered);
    let without: BTreeMap<_, _> = named_now
        .iter()
        .filter(|((_, company), _)| *company != added)
        .map(|(key, named)| (*key, *named))
        .collect();
    assert_eq!(without, named);
    let first_named = named_now
        .keys()
        .filter(|(_, company)| *company == added)
        .map(|(day, _)| *day)
        .min();
    let second = day_of(first_day()) + Duration::DAY;
    assert_eq!(
        first_named,
        second.next_day(),
        "the day that lost one of its two answers is not counted from the other"
    );
}

/// Imported, read, counted, and all but the last month removed.
async fn a_month_kept() -> (Arc<StoredDays>, Server, Uuid, String) {
    let (source, server, import) = ninety_days_imported().await;
    server.brand_company(the_brand()).await;
    server.read_and_counted().await;
    server.keep_months(json!(1)).await;
    server.host.clock().advance(Duration::days(15));
    assert!(server.removed().await > 0);
    let through = server.settings().await["removedThrough"].clone();
    let through = through.as_str().unwrap_or_default().to_owned();
    (source, server, import, through)
}

impl Server {
    /// Reads every answer that waits and counts every day that does.
    async fn read_and_counted(&self) {
        while !self.rebuilds().await.is_empty() {
            self.read_turn().await;
        }
        while self.count_turn().await {}
        self.weeks_are_their_days().await;
    }

    /// Stops the import and starts it anew, so the source is read from its first answer.
    async fn import_again(&self, import: Uuid) {
        let path = format!("/imports/{import}");
        let (status, _) = self.send(&self.owner, Method::DELETE, &path, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        self.import_whole().await;
    }

    async fn import_whole(&self) {
        let import = self.start_import().await;
        while self.import_turn(import).await.is_zero() {}
    }
}

#[tokio::test]
async fn the_answers_of_a_source_from_days_that_left_stay_out() {
    let (source, server, import, through) = a_month_kept().await;
    let kept = server.asked().await.len();
    let before = server.figures_through(&through).await;
    source.learn_day(DAYS);
    server.import_again(import).await;
    let asked = server.asked().await;
    assert_eq!(
        asked.len(),
        kept + 2,
        "only the new day of the source came in"
    );
    assert!(
        asked
            .iter()
            .all(|asked| day_of(*asked).to_string() > through)
    );
    assert_eq!(
        server.rebuilds().await.len(),
        2,
        "and only it is read and paid for"
    );
    let listed = server.imports().await;
    assert_eq!(listed["leftOutThrough"], json!(through));

    // Also when something marks those days all the same, their figures stay.
    let txn = server.txn().await;
    let days: Vec<Date> = before.0.keys().copied().collect();
    assert!(days.len() > 1, "{days:?}");
    mark_stale(&txn, &SystemIds, server.project, days, TEST_NOW)
        .await
        .expect("marked");
    txn.commit().await.expect("committed");
    server.read_and_counted().await;
    assert_eq!(server.figures_through(&through).await, before);
    let (answered, _) = server.stored_figures().await;
    let last = day_of(first_day()) + Duration::days(DAYS);
    let of_last = asked.iter().filter(|asked| day_of(**asked) == last).count();
    assert!(of_last >= 2, "the new day of the source is there");
    let counted = answered.get(&last).copied().map(usize::try_from);
    assert_eq!(counted, Some(Ok(of_last)), "the new day is counted");
}

#[tokio::test]
async fn a_history_imported_after_a_deletion_is_counted_from_its_first_day() {
    let (_, server, _, through) = a_month_kept().await;
    let (status, _) = server.delete("acme.example.com").await;
    assert_eq!(status, StatusCode::ACCEPTED);
    server.deleted_to_the_end().await;
    let settings = server.settings().await;
    assert_eq!(settings["removedThrough"], Value::Null);
    assert_eq!(
        settings["retentionMonths"],
        json!(1),
        "what the owner chose stays"
    );
    assert_eq!(server.stored_figures().await.0, BTreeMap::new());
    assert_eq!(server.imports().await["leftOutThrough"], Value::Null);
    server.import_whole().await;
    server.read_and_counted().await;
    let (answered, _) = server.stored_figures().await;
    let first = answered.keys().next().map(Date::to_string);
    assert!(first.is_some_and(|day| day < through), "{answered:?}");
}

#[tokio::test]
async fn a_merge_keeps_the_counts_of_days_whose_answers_left() {
    let server = server().await;
    server.brand_company(the_brand()).await;
    let into = server.competitor("Glow Desk").await;
    let from = server.competitor("Glow Desk Pro").await;
    let open = day_of(TEST_NOW);
    let closed = open - Duration::days(60);
    let next = closed + Duration::DAY;
    let txn = server.txn().await;
    close_days(&txn, &SystemIds, server.project, next, TEST_NOW)
        .await
        .expect("closed");
    let pair = Pair {
        prompt: server.setup.prompt,
        engine: server.setup.engine,
        country: "US".to_owned(),
    };
    let naming = |named| CompanyDay {
        named,
        positive: named,
        ..CompanyDay::default()
    };
    let counted = [
        (closed, vec![(from, 3), (into, 4)]),
        (next, vec![(from, 2)]),
        (open, vec![(from, 1)]),
    ];
    for (day, companies) in counted {
        let answered = PairDay {
            planned: 5,
            answered: 5,
            ..PairDay::default()
        };
        let named = companies
            .into_iter()
            .map(|(company, named)| ((pair.clone(), company), naming(named)));
        // The competitor that goes was tracked first, so more answers of the closed days were read for it.
        let read = [(from, 5), (into, 4)];
        let read = read.map(|(company, answers)| ((pair.clone(), company), answers));
        let counts = Counts {
            pairs: BTreeMap::from([(pair.clone(), answered)]),
            companies: named.collect(),
            reads: BTreeMap::from(read),
            ..Counts::default()
        };
        let to = Writing {
            txn: &txn,
            ids: &SystemIds,
            project: server.project,
            day,
            now: TEST_NOW,
        };
        write(&to, counts).await.expect("counts");
    }
    txn.commit().await.expect("committed");
    let merge = json!({ "into": into, "merged": [from] });
    let (status, merged) = server
        .send(&server.owner, Method::POST, "/companies/merge", Some(merge))
        .await;
    assert!(status.is_success(), "{merged}");
    let (_, named) = server.stored_figures().await;
    let expected = BTreeMap::from([((closed, into), 5), ((next, into), 2)]);
    assert_eq!(named, expected, "an open day is counted from its answers");
    let txn = server.txn().await;
    let rows = day_company::Entity::find().all(txn.conn()).await;
    for row in rows.expect("companies") {
        assert_eq!(
            row.positive, row.named,
            "no more tones than answers that name it"
        );
    }
    let rows = day_read::Entity::find()
        .filter(day_read::Column::Day.lte(next))
        .all(txn.conn())
        .await;
    let read: Vec<(i32, Vec<Uuid>)> = rows
        .expect("reads")
        .into_iter()
        .map(|row| (row.answers, row.companies))
        .collect();
    assert_eq!(read, [(5, vec![into]), (5, vec![into])]);
    server.weeks_are_their_days().await;
}
