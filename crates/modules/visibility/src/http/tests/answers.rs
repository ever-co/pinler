// SPDX-License-Identifier: Apache-2.0
//! The answers behind the figures: a filter lists exactly the answers its figures count, words are found as they stand,
//! the least positive come first over any number of pages, one answer is read whole, and a second project of the
//! workspace shows nowhere.

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::SystemIds;
use ever_pinler_db::TenantTxn;
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _};
use serde_json::{Value, json};
use time::Duration;

use super::Server;
use super::imports::{DAYS, first_day};
use crate::store::days::{day_of_each, mark_stale};
use crate::tables::answers::answer;
use crate::tables::days::day_domain;
use crate::tables::judged::verdict;
use crate::tables::kinds::{AnswerSource, MentionState, Tone};
use crate::tables::tests::{add_answers, add_setup};

impl Server {
    async fn answers(&self, query: &str) -> (StatusCode, Value) {
        let path = format!("/answers{query}");
        self.send(&self.owner, Method::GET, &path, None).await
    }

    /// The answers of a filter over all its pages.
    async fn all_answers(&self, query: &str) -> Vec<Value> {
        let mut all = Vec::new();
        let mut cursor = String::new();
        loop {
            let (status, page) = self.answers(&format!("{query}&cursor={cursor}")).await;
            assert_eq!(status, StatusCode::OK, "{page}");
            all.extend(page["answers"].as_array().cloned().unwrap_or_default());
            match page["next"].as_str() {
                Some(next) => next.clone_into(&mut cursor),
                None => return all,
            }
        }
    }

    /// Gives some verdicts on the brand these tones, one after another, and counts their days again.
    pub(super) async fn speak(&self, brand: Uuid, tones: &[Option<Tone>]) {
        let txn = self.txn().await;
        let mut spoken = verdict::Entity::find()
            .filter(verdict::Column::CompanyId.eq(brand))
            .filter(verdict::Column::State.eq(MentionState::Named))
            .order_by_desc(verdict::Column::Id)
            .all(txn.conn())
            .await
            .expect("verdicts");
        spoken.truncate(tones.len());
        assert_eq!(spoken.len(), tones.len(), "enough answers name the brand");
        let answers: Vec<Uuid> = spoken.iter().map(|one| one.answer_id).collect();
        for (one, tone) in spoken.into_iter().zip(tones) {
            let changed = verdict::ActiveModel {
                tone: Set(*tone),
                tone_confidence: Set(tone.map(|_| 0.8)),
                ..one.into()
            };
            changed.update(txn.conn()).await.expect("a tone");
        }
        self.saved_and_counted(txn, &answers).await;
    }

    /// Saves what a test changed of these answers, and counts their days again.
    pub(super) async fn saved_and_counted(&self, txn: TenantTxn, answers: &[Uuid]) {
        let days = day_of_each(&txn, answers).await.expect("their days");
        let days = days.into_values();
        let marked = mark_stale(&txn, &SystemIds, self.project, days, TEST_NOW).await;
        marked.expect("the days are counted again");
        txn.commit().await.expect("committed");
        while self.count_turn().await {}
    }
}

/// The days of the imported answers, as a filter.
fn whole_time() -> String {
    let first = first_day().date();
    let last = first + Duration::days(DAYS - 1);
    format!("?from={first}&to={last}")
}

fn ids(answers: &[Value]) -> BTreeSet<String> {
    let ids = answers.iter().filter_map(|one| one["id"].as_str());
    ids.map(str::to_owned).collect()
}

#[tokio::test]
async fn a_filter_lists_exactly_the_answers_its_figures_count() {
    let (server, _) = Server::ninety_days_counted().await;
    let days = whole_time();
    let overview = format!("/overview{days}");
    let (status, figures) = server
        .send(&server.owner, Method::GET, &overview, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{figures}");

    let all = server.all_answers(&format!("{days}&limit=70")).await;
    assert_eq!(json!(all.len()), figures["period"]["answered"]);
    assert_eq!(
        ids(&all).len(),
        all.len(),
        "no answer comes twice over the pages"
    );
    let named = server.all_answers(&format!("{days}&told=named")).await;
    assert_eq!(json!(named.len()), figures["companies"][0]["mentions"]);
    let not = server.all_answers(&format!("{days}&told=not_named")).await;
    assert_eq!(named.len() + not.len(), all.len(), "none of them declined");

    let route = all[0]["route"].as_str().expect("a route");
    let one = server.all_answers(&format!("{days}&engines={route}")).await;
    assert_eq!(one.len(), 90, "one engine, one answer a day");
    assert!(one.iter().all(|answer| answer["route"] == route), "{route}");
    let last = first_day().date() + Duration::days(DAYS - 1);
    let day = server.all_answers(&format!("?from={last}&to={last}")).await;
    assert_eq!(day.len(), 2, "{day:?}");
}

#[tokio::test]
async fn an_answer_nobody_read_says_so_and_the_list_has_as_many_as_the_overview_counts() {
    let (server, _) = Server::ninety_days_counted().await;
    let days = whole_time();
    let txn = server.txn().await;
    let newest = answer::Entity::find()
        .filter(answer::Column::ProjectId.eq(server.project))
        .filter(answer::Column::Source.eq(AnswerSource::Imported))
        .order_by_desc(answer::Column::ReceivedAt)
        .limit(3)
        .all(txn.conn())
        .await
        .expect("answers");
    let changed: Vec<Uuid> = newest.iter().map(|one| one.id).collect();
    let rulings = verdict::Entity::delete_many()
        .filter(verdict::Column::AnswerId.is_in(changed.iter().copied()))
        .exec(txn.conn())
        .await;
    rulings.expect("nobody read them");
    let [unread, empty, declined]: [answer::Model; 3] = newest.try_into().expect("three answers");
    let (unread, declined_id) = (unread.id.to_string(), declined.id.to_string());
    let empty = answer::ActiveModel {
        text: Set(String::new()),
        ..empty.into()
    };
    empty.update(txn.conn()).await.expect("an empty answer");
    let declined = answer::ActiveModel {
        refused: Set(Some(true)),
        ..declined.into()
    };
    declined.update(txn.conn()).await.expect("a refusal");
    server.saved_and_counted(txn, &changed).await;

    let all = server.all_answers(&format!("{days}&limit=70")).await;
    let (_, figures) = server
        .send(
            &server.owner,
            Method::GET,
            &format!("/overview{days}"),
            None,
        )
        .await;
    assert_eq!(json!(all.len()), figures["period"]["answered"]);
    assert_eq!(all.len(), 179, "all but the empty one");
    let mut counted = 0;
    for (told, only) in [
        ("not_read", Some(&unread)),
        ("refused", Some(&declined_id)),
        ("named", None),
        ("not_named", None),
        ("knows_nothing", None),
    ] {
        let found = server.all_answers(&format!("{days}&told={told}")).await;
        assert!(found.iter().all(|one| one["told"] == told), "{found:?}");
        if let Some(only) = only {
            assert_eq!(ids(&found), BTreeSet::from([only.clone()]), "{told}");
        }
        counted += found.len();
    }
    assert_eq!(counted, all.len(), "every answer stands in one state");

    let (_, whole) = server.answers(&format!("/{unread}")).await;
    assert_eq!(whole["told"], "not_read", "{whole}");
}

#[tokio::test]
async fn words_are_found_exactly_as_they_stand() {
    let (server, _) = Server::ninety_days_counted().await;
    let days = whole_time();
    let txn = server.txn().await;
    let newest = answer::Entity::find()
        .filter(answer::Column::ProjectId.eq(server.project))
        .filter(answer::Column::Source.eq(AnswerSource::Imported))
        .order_by_desc(answer::Column::ReceivedAt)
        .one(txn.conn())
        .await
        .expect("answers")
        .expect("an answer");
    let id = newest.id.to_string();
    let changed = answer::ActiveModel {
        text: Set("Early words. 100% of the Quayside_Guests come back. Späte Worte.".to_owned()),
        ..newest.into()
    };
    changed.update(txn.conn()).await.expect("a text");
    txn.commit().await.expect("the text");

    for words in [
        "100%25%20of",
        "quayside_guests",
        "QUAYSIDE",
        "SP%C3%84TE%20worte",
    ] {
        let (status, found) = server.answers(&format!("{days}&text={words}")).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        assert_eq!(found["answers"][0]["id"], json!(id), "{words}: {found}");
        assert_eq!(
            found["answers"].as_array().map(Vec::len),
            Some(1),
            "{words}"
        );
    }
    let (_, found) = server
        .answers(&format!("{days}&text=quayside_guests"))
        .await;
    assert_eq!(
        found["answers"][0]["excerpt"],
        json!({ "before": "Early words. 100% of the ", "marked": "Quayside_Guests", "after": " come back. Späte Worte." })
    );
    let (_, none) = server
        .answers(&format!("{days}&text=quaysideXguests"))
        .await;
    assert_eq!(none["answers"], json!([]), "an underscore is no wildcard");
}

#[tokio::test]
async fn the_least_positive_come_first_over_the_pages() {
    let (server, brand) = Server::ninety_days_counted().await;
    let days = whole_time();
    let given = [
        Some(Tone::Positive),
        Some(Tone::Negative),
        Some(Tone::Mixed),
        Some(Tone::Negative),
        Some(Tone::Neutral),
    ];
    server.speak(brand, &given).await;
    let sorted = server
        .all_answers(&format!("{days}&told=named&order=least_positive&limit=2"))
        .await;
    let tones: Vec<&str> = sorted
        .iter()
        .filter_map(|one| one["tone"].as_str())
        .collect();
    let rank = |tone: &str| {
        ["negative", "mixed", "neutral", "positive"]
            .iter()
            .position(|one| *one == tone)
    };
    assert!(tones.is_sorted_by_key(|tone| rank(tone)), "{tones:?}");
    assert_eq!(tones[..2], ["negative", "negative"]);
    assert_eq!(ids(&sorted).len(), sorted.len(), "no answer comes twice");
    let negative = server.all_answers(&format!("{days}&tone=negative")).await;
    assert_eq!(ids(&negative), ids(&sorted[..2]));
}

#[tokio::test]
async fn a_second_project_of_the_workspace_is_in_no_list_and_no_sum_of_the_first() {
    let (server, _) = Server::ninety_days_counted().await;
    let days = format!("?from={}&to={}", first_day().date(), TEST_NOW.date());
    let read = async || {
        let mut found = Vec::new();
        for path in [
            format!("/answers{days}&limit=5"),
            format!("/overview{days}"),
            format!("/breakdown{days}"),
            format!("/breakdown{days}&by=engine"),
            format!("/sources{days}"),
            format!("/sources/reviews.example.com/pages{days}"),
            format!("/tone{days}"),
        ] {
            let (status, view) = server.send(&server.owner, Method::GET, &path, None).await;
            assert_eq!(status, StatusCode::OK, "{path}: {view}");
            found.push((path, view));
        }
        found
    };
    let before = read().await;

    let txn = server.txn().await;
    let other = add_setup(&txn).await.expect("a second project");
    add_answers(&txn, &other).await.expect("its answers");
    let counted = day_domain::Entity::find()
        .filter(day_domain::Column::ProjectId.eq(other.project))
        .count(txn.conn())
        .await;
    assert_eq!(counted.expect("its days"), 1, "it cites a page too");
    let theirs = answer::Entity::find()
        .filter(answer::Column::ProjectId.eq(other.project))
        .one(txn.conn())
        .await
        .expect("answers")
        .expect("its answer");
    txn.commit().await.expect("committed");

    for ((path, was), (_, is)) in before.iter().zip(read().await) {
        assert_eq!(*was, is, "{path}");
    }
    let path = format!("/answers/{}", theirs.id);
    let (status, refused) = server.send(&server.owner, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
}

#[tokio::test]
async fn one_answer_is_read_whole_and_only_in_its_project() {
    let (server, _) = Server::ninety_days_counted().await;
    let days = whole_time();
    let (_, page) = server.answers(&format!("{days}&limit=1")).await;
    let row = &page["answers"][0];
    let path = format!("/answers/{}", row["id"].as_str().expect("an id"));
    let (status, whole) = server.send(&server.owner, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{whole}");
    assert_eq!(whole["prompt"], row["prompt"]);
    assert_eq!(whole["searches"], json!(["salon buchungssoftware"]));
    assert_eq!(whole["sources"][0]["domain"], "reviews.example.com");
    assert_eq!(whole["rulings"][0]["own"], true);
    let (status, _) = server
        .send(
            &server.owner,
            Method::GET,
            &format!("/answers/{}", Uuid::nil()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    for (query, code) in [
        ("?limit=0", "invalid_limit"),
        ("?limit=101", "invalid_limit"),
        ("?cursor=later", "invalid_cursor"),
        ("?days=0", "invalid_period"),
    ] {
        let (status, refused) = server.answers(query).await;
        let found = (status, refused["code"].as_str());
        assert_eq!(
            found,
            (StatusCode::UNPROCESSABLE_ENTITY, Some(code)),
            "{query}"
        );
    }
}
