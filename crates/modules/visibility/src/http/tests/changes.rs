// SPDX-License-Identifier: Apache-2.0
//! A source is new when at least two answers of the period cite it and none of the period before did; gone is the same
//! seen from the period before. The sources of a prompt are settled while its answers cite the same day after day.

use axum::http::{Method, StatusCode};
use ever_pinler_core::clock::Clock as _;
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use serde_json::{Value, json};
use time::{Date, Duration};

use super::Server;
use super::feed::THEIR_SITE;
use super::imports::{DAYS, first_day};
use crate::store::days::mark_stale;
use crate::store::retention::{close_days, remove_some};
use crate::tables::answers::{answer, citation};
use crate::tables::days::{day_domain, day_pair};

const NEW_PAGE: &str = "https://guides.example.org/salon-software";

impl Server {
    async fn source_changes(&self, from: Date, to: Date, more: &str) -> Value {
        let path = format!("/sources/changes?from={from}&to={to}{more}");
        let (status, found) = self.send(&self.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        found
    }

    /// From a day on, the answers that cited the site of the brand cite another page.
    async fn cite_another_page_from(&self, first: Date) {
        let txn = self.txn().await;
        let since = answer::Entity::find()
            .filter(answer::Column::AskedAt.gte(first.midnight().assume_utc()))
            .all(txn.conn())
            .await
            .expect("answers");
        citation::Entity::update_many()
            .col_expr(citation::Column::Url, Expr::value(NEW_PAGE))
            .col_expr(
                citation::Column::PageKey,
                Expr::value("guides.example.org/salon-software"),
            )
            .col_expr(citation::Column::Domain, Expr::value("guides.example.org"))
            .filter(citation::Column::Domain.eq("acme.test"))
            .filter(citation::Column::AnswerId.is_in(since.iter().map(|one| one.id)))
            .exec(txn.conn())
            .await
            .expect("changed");
        let days = since.iter().map(|one| one.asked_at.date());
        let now = self.host.clock().now();
        let marked = mark_stale(&txn, &SystemIds, self.project, days, now).await;
        marked.expect("marked");
        txn.commit().await.expect("committed");
        while self.count_turn().await {}
    }
}

#[tokio::test]
async fn a_source_that_only_one_period_cites_twice_is_new_or_gone() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let first = last - Duration::days(4);
    let same = server.source_changes(first, last, "").await;
    assert_eq!(same["compared"], true);
    let none = json!({ "allDomains": 0, "domains": [], "allPages": 0, "pages": [] });
    assert_eq!(
        (&same["new"], &same["dropped"]),
        (&none, &none),
        "both periods cite the same"
    );
    let earliest = first_day().date();
    let began = server
        .source_changes(earliest, earliest + Duration::DAY, "")
        .await;
    assert_eq!(
        began["compared"], false,
        "nothing was cited before: {began}"
    );
    assert_eq!(began["new"], none);

    server.cite_another_page_from(first).await;
    let moved = server.source_changes(first, last, "").await;
    let new = &moved["new"];
    assert_eq!(
        (&new["allDomains"], &new["allPages"]),
        (&json!(1), &json!(1)),
        "{moved}"
    );
    assert_eq!(
        (
            &new["domains"][0]["domain"],
            &new["domains"][0]["citations"]
        ),
        (&json!("guides.example.org"), &json!(5))
    );
    assert_eq!(
        (&new["pages"][0]["url"], &new["pages"][0]["citations"]),
        (&json!(NEW_PAGE), &json!(5))
    );
    let gone = &moved["dropped"];
    assert_eq!(
        (&gone["allDomains"], &gone["allPages"]),
        (&json!(1), &json!(1)),
        "{moved}"
    );
    assert_eq!(gone["domains"][0]["domain"], "acme.test");

    let once = server.source_changes(first, first, "").await;
    assert_eq!(
        (&once["new"], &once["dropped"]),
        (&none, &none),
        "one citation is chance: {once}"
    );
    let other = server
        .source_changes(first, last, "&engines=search-overview")
        .await;
    assert_eq!(
        (&other["new"], &other["dropped"]),
        (&none, &none),
        "that engine cites the same: {other}"
    );
}

#[tokio::test]
async fn pages_are_left_out_once_the_answers_of_the_period_before_left() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let first = last - Duration::days(4);
    let kept = server.source_changes(first, last, "").await;
    assert_eq!(kept["pagesCompared"], true, "{kept}");
    server.cite_another_page_from(first).await;

    let through = first - Duration::DAY;
    let txn = server.txn().await;
    let now = server.host.clock().now();
    let closed = close_days(&txn, &SystemIds, server.project, through, now).await;
    closed.expect("the days closed");
    let gone = remove_some(&txn, server.project, through, 500).await;
    assert!(gone.expect("removed").is_some());
    txn.commit().await.expect("committed");

    let moved = server.source_changes(first, last, "").await;
    assert_eq!(
        (&moved["compared"], &moved["pagesCompared"]),
        (&json!(true), &json!(false))
    );
    for (side, domain) in [("new", "guides.example.org"), ("dropped", "acme.test")] {
        assert_eq!(moved[side]["domains"][0]["domain"], domain, "{moved}");
        assert_eq!(
            (&moved[side]["pages"], &moved[side]["allPages"]),
            (&json!([]), &json!(0)),
            "nobody knows which pages those answers cited: {moved}"
        );
    }
}

#[tokio::test]
async fn a_domain_is_new_from_its_second_answer_however_many_of_its_pages_one_answer_cites() {
    let (server, _) = Server::ninety_days_counted().await;
    let day = first_day().date() + Duration::days(DAYS - 1);
    let txn = server.txn().await;
    let cites = citation::Entity::find()
        .filter(citation::Column::Domain.eq("acme.test"))
        .all(txn.conn())
        .await
        .expect("citations");
    let asked = answer::Entity::find()
        .filter(answer::Column::AskedAt.gte(day.midnight().assume_utc()))
        .filter(answer::Column::AskedAt.lt((day + Duration::DAY).midnight().assume_utc()))
        .filter(answer::Column::Id.is_in(cites.iter().map(|one| one.answer_id)))
        .one(txn.conn())
        .await;
    let asked = asked.expect("answers").expect("the answer of the last day");
    let one = cites.into_iter().find(|one| one.answer_id == asked.id);
    let one = one.expect("its citation");
    for (place, page) in [(7, "one"), (8, "two")] {
        let mut row = citation::ActiveModel::from(one.clone()).reset_all();
        row.id = Set(SystemIds.next());
        row.position = Set(place);
        row.url = Set(format!("https://guides.example.org/{page}"));
        row.page_key = Set(format!("guides.example.org/{page}"));
        row.domain = Set("guides.example.org".to_owned());
        row.insert(txn.conn()).await.expect("one more citation");
    }
    server.saved_and_counted(txn, &[asked.id]).await;
    let found = server.source_changes(day, day, "").await;
    assert_eq!(found["compared"], true);
    assert_eq!(found["new"]["domains"], json!([]), "one answer: {found}");
}

#[tokio::test]
async fn the_sources_of_a_prompt_are_settled_until_its_answers_cite_others() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let read = async |from: Date| -> Vec<Value> {
        let path = format!("/sources/stability?from={from}&to={last}");
        let (status, found) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        assert_eq!(found["all"], 2, "both prompts: {found}");
        found["prompts"].as_array().cloned().unwrap_or_default()
    };
    let month = last - Duration::days(29);
    for prompt in read(month).await {
        assert_eq!(
            (&prompt["stability"], &prompt["label"]),
            (&json!(100.0), &json!("settled"))
        );
        assert_eq!(
            (&prompt["compared"], &prompt["few"]),
            (&json!(14), &json!(false))
        );
    }

    // From the day before the last on, one of them cites another page: one of its last three comparisons differs.
    server.cite_another_page_from(last - Duration::DAY).await;
    let after = read(last - Duration::days(3)).await;
    assert_eq!(
        after[0]["prompt"], "Best salon booking app",
        "the least settled first"
    );
    let share = after[0]["stability"].as_f64().unwrap_or_default();
    assert!((share - 200.0 / 3.0).abs() < 1e-9, "{share}");
    assert_eq!(
        (&after[0]["label"], &after[0]["compared"]),
        (&json!("contested"), &json!(3))
    );
    assert_eq!(after[1]["label"], "settled");
    let short = read(last - Duration::DAY).await;
    assert_eq!(short[0]["few"], true, "one comparison says little");

    let new = after[0]["promptId"].as_str().and_then(|id| id.parse().ok());
    let new: Uuid = new.expect("the id of the prompt");
    let early = last - Duration::days(2);
    let txn = server.txn().await;
    let pairs = day_pair::Entity::delete_many()
        .filter(day_pair::Column::PromptId.eq(new))
        .filter(day_pair::Column::Day.lt(early))
        .exec(txn.conn())
        .await;
    pairs.expect("asked for three days");
    let domains = day_domain::Entity::delete_many()
        .filter(day_domain::Column::PromptId.eq(new))
        .filter(day_domain::Column::Day.lt(early))
        .exec(txn.conn())
        .await;
    domains.expect("asked for three days");
    txn.commit().await.expect("committed");
    let found = read(month).await;
    let few = |at: usize| (found[at]["few"].clone(), found[at]["label"].clone());
    assert_eq!(few(0), (json!(false), json!("settled")));
    assert_eq!(
        few(1),
        (json!(true), json!("contested")),
        "what two comparisons say comes last"
    );
}

#[tokio::test]
async fn a_second_project_of_the_workspace_is_in_no_comparison_of_the_first() {
    let (server, _) = Server::ninety_days_counted().await;
    server.host.clock().advance(Duration::DAY);
    let to = TEST_NOW.date();
    let from = to - Duration::days(5);
    let read = async || {
        let mut found = Vec::new();
        for of in ["changes", "stability"] {
            let path = format!("/sources/{of}?from={from}&to={to}");
            let (status, view) = server.send(&server.owner, Method::GET, &path, None).await;
            assert_eq!(status, StatusCode::OK, "{view}");
            found.push(view);
        }
        found
    };
    let before = read().await;
    assert_eq!(before[0]["pagesCompared"], true, "{}", before[0]);
    server.add_second_project().await;
    let after = read().await;
    assert!(!after[0].to_string().contains(THEIR_SITE), "{}", after[0]);
    assert_eq!(after, before);
}

#[tokio::test]
async fn only_days_that_are_over_and_were_answered_are_compared() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let (today, declined) = (last + Duration::DAY, last - Duration::days(2));
    let txn = server.txn().await;
    let domains = day_domain::Entity::delete_many()
        .filter(day_domain::Column::Day.is_in([today, declined]))
        .exec(txn.conn())
        .await;
    domains.expect("two days that cite nothing");
    let pairs = day_pair::Entity::delete_many()
        .filter(day_pair::Column::Day.eq(today))
        .exec(txn.conn())
        .await;
    pairs.expect("today, empty");
    let pairs = day_pair::Entity::find()
        .filter(day_pair::Column::Day.eq(last))
        .all(txn.conn())
        .await;
    for pair in pairs.expect("the pairs of yesterday") {
        let mut row = day_pair::ActiveModel::from(pair).reset_all();
        row.id = Set(SystemIds.next());
        row.day = Set(today);
        row.insert(txn.conn()).await.expect("a pair of today");
    }
    let refused = day_pair::Entity::update_many()
        .col_expr(
            day_pair::Column::Refused,
            Expr::col(day_pair::Column::Answered),
        )
        .filter(day_pair::Column::Day.eq(declined))
        .exec(txn.conn())
        .await;
    refused.expect("a day of refused answers");
    txn.commit().await.expect("committed");

    let from = last - Duration::days(5);
    let path = format!("/sources/stability?from={from}&to={today}");
    let (status, found) = server.send(&server.owner, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    for at in 0..2 {
        let prompt = &found["prompts"][at];
        assert_eq!(
            (&prompt["stability"], &prompt["compared"]),
            (&json!(100.0), &json!(4)),
            "five days with an answer follow each other: {found}"
        );
    }
}
