// SPDX-License-Identifier: Apache-2.0
//! The data feed: its pages hold every answer once in the order they were stored, the same cursor gives the same rows,
//! the last one brings what came since, and the days add up to the figures.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::{Method, StatusCode};
use ever_pinler_core::clock::Clock as _;
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};

use super::imports::first_day;
use super::{Server, server, the_brand};
use crate::domain::caps::day_of;
use crate::store::days::mark_stale;
use crate::tables::answers::{answer, citation, slot};
use crate::tables::days::day_domain;
use crate::tables::kinds::SlotState;
use crate::tables::tests::{add_answers, add_setup};
use crate::tables::work::rebuild;

/// A site only the second project of a workspace has in its answers.
pub(super) const THEIR_SITE: &str = "their-guide.example.com";

impl Server {
    /// Makes of a stored answer what the asking keeps when an engine declines or says nothing: nobody reads it.
    async fn never_read(&self, id: Uuid, refused: bool) {
        let txn = self.txn().await;
        let changed = answer::Entity::update_many()
            .col_expr(answer::Column::Refused, Expr::value(refused))
            .filter(answer::Column::Id.eq(id))
            .exec(txn.conn())
            .await;
        changed.expect("changed");
        let taken = rebuild::Entity::delete_many()
            .filter(rebuild::Column::AnswerId.eq(id))
            .exec(txn.conn())
            .await;
        taken.expect("off the queue");
        txn.commit().await.expect("committed");
    }

    /// A second project of the workspace. Its answer of today cites one page twice, one more sample of the day is still
    /// planned, the answer waits to be read and the day to be counted.
    pub(super) async fn add_second_project(&self) {
        let txn = self.txn().await;
        let other = add_setup(&txn).await.expect("a second project");
        add_answers(&txn, &other).await.expect("its answers");
        let conn = txn.conn();
        let slot = slot::Entity::find()
            .filter(slot::Column::ProjectId.eq(other.project))
            .one(conn)
            .await;
        let slot = slot.expect("slots").expect("its slot");
        let mut planned = slot::ActiveModel::from(slot);
        planned.state = Set(SlotState::Planned);
        planned.update(conn).await.expect("still planned");
        let cited = citation::Entity::find()
            .filter(citation::Column::ProjectId.eq(other.project))
            .one(conn)
            .await;
        let cited = cited.expect("citations").expect("its citation");
        for position in [1, 2] {
            let mut row = citation::ActiveModel::from(cited.clone()).reset_all();
            row.id = Set(SystemIds.next());
            row.position = Set(position);
            row.url = Set(format!("https://{THEIR_SITE}/apps"));
            row.page_key = Set(format!("{THEIR_SITE}/apps"));
            row.domain = Set(THEIR_SITE.to_owned());
            row.insert(conn).await.expect("one more citation");
        }
        let counted = day_domain::Entity::update_many()
            .col_expr(day_domain::Column::Domain, Expr::value(THEIR_SITE))
            .filter(day_domain::Column::ProjectId.eq(other.project))
            .exec(conn)
            .await;
        assert_eq!(counted.expect("its day").rows_affected, 1);
        txn.commit().await.expect("committed");
    }

    async fn feed(&self, path: &str) -> Value {
        let (status, page) = self.send(&self.owner, Method::GET, path, None).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        page
    }

    /// Every page of a feed after a cursor: the rows of a list, and the last cursor.
    async fn whole_feed(
        &self,
        path: &str,
        list: &str,
        after: Option<&str>,
    ) -> (Vec<Value>, String) {
        let (mut rows, mut cursor) = (Vec::new(), after.map(str::to_owned));
        loop {
            let asked = cursor.as_ref().map_or_else(
                || format!("{path}?limit=40"),
                |cursor| format!("{path}?limit=40&cursor={cursor}"),
            );
            let page = self.feed(&asked).await;
            assert_eq!(
                page,
                self.feed(&asked).await,
                "the same cursor, the same rows"
            );
            rows.extend(page[list].as_array().cloned().unwrap_or_default());
            cursor = page["next"].as_str().map(str::to_owned);
            if page["more"] == false {
                return (rows, cursor.expect("a cursor to keep"));
            }
        }
    }
}

#[tokio::test]
async fn the_feed_gives_each_answer_once_and_goes_on_where_it_ended() {
    let (server, _) = Server::ninety_days_counted().await;
    let early = server.feed("/feed?limit=40").await;
    assert_eq!(
        (&early["answers"], &early["next"]),
        (&json!([]), &Value::Null),
        "just stored"
    );
    server.host.clock().advance(Duration::minutes(16));
    let (rows, last) = server.whole_feed("/feed", "answers", None).await;
    let ids: Vec<&str> = rows.iter().filter_map(|row| row["id"].as_str()).collect();
    assert!(ids.is_sorted(), "in the order they were stored");
    let txn = server.txn().await;
    let stored = answer::Entity::find()
        .count(txn.conn())
        .await
        .expect("a count");
    assert_eq!(u64::try_from(ids.len()), Ok(stored));
    assert_eq!(
        ids.iter().collect::<BTreeSet<_>>().len(),
        ids.len(),
        "each once"
    );

    let page = server.feed("/feed?limit=5").await;
    let of_page: BTreeSet<&str> = ids.iter().take(5).copied().collect();
    for list in ["verdicts", "citations"] {
        let rows = page[list].as_array().cloned().unwrap_or_default();
        assert!(!rows.is_empty(), "{list}");
        assert!(
            rows.iter()
                .all(|row| of_page.contains(row["answerId"].as_str().unwrap_or_default())),
            "{list}"
        );
    }

    let nothing = server.feed(&format!("/feed?limit=40&cursor={last}")).await;
    assert_eq!(
        (&nothing["answers"], &nothing["next"]),
        (&json!([]), &json!(last))
    );
    let new = server.judged_answer(&[]).await;
    server.host.clock().advance(Duration::minutes(16));
    let since = server.feed(&format!("/feed?cursor={last}")).await;
    let found: Vec<&Value> = since["answers"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| &row["id"])
        .collect();
    assert_eq!(found, [&json!(new)]);
}

#[tokio::test]
async fn an_empty_cursor_asks_for_the_first_page() {
    let (server, _) = Server::ninety_days_counted().await;
    for path in ["/feed?limit=5", "/feed/days?limit=5"] {
        let first = server.feed(path).await;
        assert_eq!(server.feed(&format!("{path}&cursor=")).await, first);
    }
    server.host.clock().advance(Duration::minutes(16));
    let first = server.feed("/feed?limit=5&cursor=").await;
    assert_eq!(first["answers"].as_array().map(Vec::len), Some(5));
}

#[tokio::test]
async fn a_second_project_of_the_workspace_is_in_no_feed_of_the_first_and_holds_none() {
    let (server, _) = Server::ninety_days_counted().await;
    server.host.clock().advance(Duration::DAY);
    let read = async || {
        let answers = server.whole_feed("/feed", "answers", None).await;
        let days = server.whole_feed("/feed/days", "days", None).await;
        let companies = server.whole_feed("/feed/days", "companies", None).await;
        [answers, days, companies]
    };
    let before = read().await;
    let last = before[1].0.last().map(|row| row["day"].clone());
    assert_eq!(last, Some(json!(day_of(TEST_NOW).to_string())));
    server.add_second_project().await;
    assert_eq!(read().await, before);
}

#[tokio::test]
async fn an_answer_nobody_reads_is_given_with_its_state_and_one_that_waits_holds_the_feed() {
    let server = server().await;
    server.brand_company(the_brand()).await;
    let texts = [
        "Acme Booking leads.",
        "I cannot recommend products.",
        "",
        "Birch leads.",
    ];
    let stored = server
        .store_answers(&texts.map(str::to_owned), TEST_NOW)
        .await;
    server.never_read(stored[1], true).await;
    server.never_read(stored[2], false).await;
    server.host.clock().advance(Duration::minutes(16));
    let given = async || -> Vec<(Value, Value)> {
        let page = server.feed("/feed").await;
        let rows = page["answers"].as_array().cloned().unwrap_or_default();
        rows.iter()
            .map(|row| (row["id"].clone(), row["state"].clone()))
            .collect()
    };
    let before = given().await;
    assert_eq!(
        before.len(),
        1,
        "the answer of the set-up; the next one waits to be read: {before:?}"
    );
    while !server.rebuilds().await.is_empty() {
        server.read_turn().await;
    }
    let expected: Vec<(Value, Value)> = stored
        .iter()
        .zip(["read", "refused", "empty", "read"])
        .map(|(id, state)| (json!(id), json!(state)))
        .collect();
    assert_eq!(given().await[1..], expected);
}

#[tokio::test]
async fn the_feed_of_days_gives_the_visibility_of_the_app() {
    let (server, brand) = Server::ninety_days_counted().await;
    let rival = server.setup.company;
    let (days, _) = server.whole_feed("/feed/days", "days", None).await;
    let (rows, _) = server.whole_feed("/feed/days", "companies", None).await;
    let read: i64 = days.iter().filter_map(|row| row["read"].as_i64()).sum();
    let read_for = |company: Uuid| -> i64 {
        let of = rows.iter().filter(|row| row["companyId"] == json!(company));
        of.filter_map(|row| row["read"].as_i64()).sum()
    };
    assert_eq!((read_for(brand), read_for(rival)), (read, read));
    assert!(
        rows.iter()
            .any(|row| row["companyId"] == json!(rival) && row["named"] == 0),
        "a company no answer names is there with what was read for it"
    );

    let mut pairs: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for row in rows.iter().filter(|row| row["companyId"] == json!(rival)) {
        let pair = format!("{} {} {}", row["promptId"], row["engineId"], row["country"]);
        let sums = pairs.entry(pair).or_default();
        sums.0 += row["named"].as_f64().unwrap_or_default();
        sums.1 += row["read"].as_f64().unwrap_or_default();
    }
    let shares: Vec<f64> = pairs.values().map(|(named, read)| named / read).collect();
    let count = f64::from(u32::try_from(shares.len()).expect("a few"));
    let mean = shares.iter().sum::<f64>() / count;
    let yesterday = day_of(TEST_NOW) - Duration::DAY;
    let path = format!("/overview?from={}&to={yesterday}", first_day().date());
    let shown = server.feed(&path).await;
    let companies = shown["companies"].as_array().cloned().unwrap_or_default();
    let of_rival = companies.iter().find(|one| one["id"] == json!(rival));
    let shown = of_rival.and_then(|one| one["visibility"]["value"].as_f64());
    let shown = shown.expect("a figure");
    assert!((shown - mean).abs() < 1e-9, "{shown} is not {mean}");
}

#[tokio::test]
async fn a_day_is_not_given_while_an_answer_of_it_may_still_come_or_waits_to_be_read() {
    let (server, _) = Server::ninety_days_counted().await;
    let days = async || {
        let (rows, _) = server.whole_feed("/feed/days", "days", None).await;
        let days = rows.iter().filter_map(|row| row["day"].as_str());
        days.collect::<BTreeSet<&str>>().len()
    };
    let all = days().await;
    let middle = first_day() + Duration::days(40);
    let txn = server.txn().await;
    let slot = slot::Entity::find().one(txn.conn()).await;
    let slot = slot.expect("slots").expect("the slot of the set-up");
    drop(txn);
    let set = async |due_at: OffsetDateTime, state: SlotState| {
        let txn = server.txn().await;
        let mut row = slot::ActiveModel::from(slot.clone());
        row.due_at = Set(due_at);
        row.state = Set(state);
        row.update(txn.conn()).await.expect("a slot");
        txn.commit().await.expect("committed");
    };
    for state in [SlotState::Planned, SlotState::Running] {
        set(middle, state).await;
        assert_eq!(days().await, 40, "{state:?}");
    }
    set(slot.due_at, slot.state).await;
    assert_eq!(days().await, all);

    let late = "Acme Booking came late.".to_owned();
    server.store_answers(&[late], middle).await;
    assert_eq!(days().await, 40, "nobody read it yet");
    let (_, given) = server.whole_feed("/feed/days", "days", None).await;
    let since = server.feed(&format!("/feed/days?cursor={given}")).await;
    assert_eq!(
        (&since["days"], &since["more"]),
        (&json!([]), &json!(false))
    );
    while !server.rebuilds().await.is_empty() {
        server.read_turn().await;
    }
    while server.count_turn().await {}
    assert_eq!(days().await, all);
}

#[tokio::test]
async fn the_feed_of_days_adds_up_to_the_answers_and_waits_for_a_day_to_be_counted() {
    let (server, brand) = Server::ninety_days_counted().await;
    let (rows, last) = server.whole_feed("/feed/days", "days", None).await;
    let answered: i64 = rows.iter().filter_map(|row| row["answered"].as_i64()).sum();
    let (mut stored, mut named) = server.stored_figures().await;
    let today = day_of(server.host.clock().now());
    stored.retain(|day, _| *day < today);
    named.retain(|(day, _), _| *day < today);
    let past: i32 = stored.values().sum();
    assert_eq!(answered, i64::from(past));
    let (companies, _) = server.whole_feed("/feed/days", "companies", None).await;
    let of_brand = companies
        .iter()
        .filter(|row| row["companyId"] == json!(brand));
    let told: i64 = of_brand.filter_map(|row| row["named"].as_i64()).sum();
    let expected: i32 = named
        .iter()
        .filter(|((_, id), _)| *id == brand)
        .map(|(_, count)| count)
        .sum();
    assert_eq!(told, i64::from(expected));
    assert_eq!(
        server.feed(&format!("/feed/days?cursor={last}")).await["days"],
        json!([])
    );

    let middle = *stored.keys().nth(40).expect("a day");
    let txn = server.txn().await;
    let now = server.host.clock().now();
    let marked = mark_stale(&txn, &SystemIds, server.project, [middle], now).await;
    marked.expect("marked");
    txn.commit().await.expect("committed");
    let (rows, _) = server.whole_feed("/feed/days", "days", None).await;
    let days: BTreeSet<&str> = rows.iter().filter_map(|row| row["day"].as_str()).collect();
    assert_eq!(days.len(), 40, "the days before the one that waits");

    for path in [
        "/feed?limit=0",
        "/feed?limit=501",
        "/feed?cursor=no",
        "/feed/days?cursor=no",
        "/feed/days?limit=0",
    ] {
        let (status, _) = server.send(&server.owner, Method::GET, path, None).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path}");
    }
}
