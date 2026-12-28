// SPDX-License-Identifier: Apache-2.0
//! The counts of the days: what the day tables hold equals what the samples, answers and verdicts themselves say, for
//! sampled and imported answers, and a day is counted again whenever one of them changes.

use std::collections::BTreeMap;

use ever_pinler_core::id::SystemIds;
use ever_pinler_jobs::{JobError, JobHandler as _};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::QueryOrder;
use sea_orm::entity::prelude::*;
use time::{Date, Duration};

use super::imports::ninety_days_imported;
use super::sampling::{Answering, choice, job};
use super::{Server, server, server_with_engine, the_brand};
use crate::VisibilityModule;
use crate::domain::caps::day_of;
use crate::domain::days::is_named;
use crate::store::days::{counted, mark_stale, next_stale};
use crate::summarising::{CountDays, SUMMARISE};
use crate::tables::answers::{answer, citation, slot};
use crate::tables::days::{day_company, day_domain, day_pair, day_search, stale_day};
use crate::tables::judged::verdict;
use crate::tables::kinds::SlotState;

/// The days of one table row type, for sums over them.
type PerDay = BTreeMap<Date, i64>;

impl Server {
    /// One turn of the counting, as its job runs it. True: more days wait.
    pub(super) async fn count_turn(&self) -> bool {
        let cx = self.host.context(&VisibilityModule);
        match CountDays.run(&cx, &job(SUMMARISE, self.project)).await {
            Ok(()) => false,
            Err(JobError::NotNow { .. }) => true,
            Err(error) => panic!("a turn of the counting failed: {error}"),
        }
    }

    async fn day_pairs(&self) -> Vec<day_pair::Model> {
        let txn = self.txn().await;
        let found = day_pair::Entity::find()
            .filter(day_pair::Column::ProjectId.eq(self.project))
            .order_by_asc(day_pair::Column::Day);
        found.all(txn.conn()).await.expect("day pairs")
    }

    /// The answers that name a company, by the day they count for: from the day table, and from the verdicts themselves.
    async fn named_both_ways(&self, company: Uuid) -> (PerDay, PerDay) {
        let txn = self.txn().await;
        let conn = txn.conn();
        let rows = day_company::Entity::find()
            .filter(day_company::Column::CompanyId.eq(company))
            .all(conn)
            .await
            .expect("day companies");
        let mut counted = PerDay::new();
        for row in rows.into_iter().filter(|row| row.named > 0) {
            *counted.entry(row.day).or_default() += i64::from(row.named);
        }
        let slots = slot::Entity::find().all(conn).await.expect("slots");
        let answers = answer::Entity::find().all(conn).await.expect("answers");
        let verdicts = verdict::Entity::find()
            .filter(verdict::Column::CompanyId.eq(company))
            .all(conn)
            .await
            .expect("verdicts");
        let mut told = PerDay::new();
        for verdict in verdicts.into_iter().filter(|one| is_named(one.state)) {
            let answer = answers.iter().find(|one| one.id == verdict.answer_id);
            let answer = answer.expect("the answer of the verdict");
            let slot = slots.iter().find(|one| Some(one.id) == answer.slot_id);
            let at = slot.map_or(answer.asked_at, |slot| slot.due_at);
            *told.entry(day_of(at)).or_default() += 1;
        }
        (counted, told)
    }
}

#[tokio::test]
async fn a_day_holds_what_its_samples_and_answers_say() {
    let server = server_with_engine(Answering::new(false)).await;
    let mut by_names = the_brand();
    by_names["judgeMode"] = "names".into();
    let brand = server.brand_company(by_names).await;
    server
        .choose(&[
            choice("test-model", 1, true),
            choice("test-search", 1, true),
        ])
        .await;
    server.run_and_answer().await;
    server.read_turn().await;
    assert!(
        server.queued(SUMMARISE.as_str()).contains(&server.project),
        "an answer has its day counted"
    );
    while server.count_turn().await {}

    let today = day_of(TEST_NOW);
    let pairs = server.day_pairs().await;
    let run: Vec<_> = pairs.iter().filter(|one| one.day == today).collect();
    let sum = |of: fn(&day_pair::Model) -> i32| run.iter().map(|one| of(one)).sum::<i32>();
    let txn = server.txn().await;
    let conn = txn.conn();
    let slots = slot::Entity::find().all(conn).await.expect("slots");
    let due: Vec<_> = slots
        .iter()
        .filter(|one| day_of(one.due_at) == today && one.due_at <= TEST_NOW)
        .collect();
    let ended = |states: &[SlotState]| {
        let found = due.iter().filter(|one| states.contains(&one.state)).count();
        i32::try_from(found).unwrap_or_default()
    };
    assert!(ended(&[SlotState::Answered]) >= 2, "{due:?}");
    let imported = answer::Entity::find()
        .filter(answer::Column::SlotId.is_null())
        .all(conn)
        .await
        .expect("answers");
    let imported = imported.iter().filter(|one| day_of(one.asked_at) == today);
    let imported = i32::try_from(imported.count()).unwrap_or_default();
    assert_eq!(
        sum(|one| one.answered),
        ended(&[SlotState::Answered, SlotState::Refused]) + imported
    );
    assert_eq!(
        sum(|one| one.planned),
        i32::try_from(due.len()).unwrap_or_default() + imported
    );
    let (counted, told) = server.named_both_ways(brand).await;
    assert_eq!(counted, told);
    let answers = answer::Entity::find().all(conn).await.expect("answers");
    // The seeded sample of these tests does not name its answer, so that one never came in as an answer does.
    let came: Vec<Uuid> = answers
        .iter()
        .map(|one| one.id)
        .filter(|id| slots.iter().any(|slot| slot.answer_id == Some(*id)))
        .collect();
    let cited = citation::Entity::find()
        .filter(citation::Column::AnswerId.is_in(came))
        .count(conn)
        .await
        .expect("links");
    let domains = day_domain::Entity::find().all(conn).await;
    let citations: i32 = domains
        .expect("domains")
        .iter()
        .map(|one| one.citations)
        .sum();
    assert_eq!(u64::try_from(citations).unwrap_or_default(), cited);
}

#[tokio::test]
async fn ninety_imported_days_are_counted_a_month_at_a_turn() {
    let (_, server, _) = ninety_days_imported().await;
    let brand = server.brand_company(the_brand()).await;
    while !server.rebuilds().await.is_empty() {
        server.read_turn().await;
    }
    let mut turns = 1;
    while server.count_turn().await {
        turns += 1;
    }
    assert!((3..=4).contains(&turns), "{turns} turns");
    let pairs = server.day_pairs().await;
    let imported: Vec<_> = pairs
        .iter()
        .filter(|one| one.day < day_of(TEST_NOW))
        .collect();
    assert_eq!(imported.len(), 180, "an app and a model a day");
    assert!(
        imported
            .iter()
            .all(|one| (one.planned, one.answered) == (1, 1))
    );
    let (counted, told) = server.named_both_ways(brand).await;
    assert!(counted.len() >= 90, "the brand is named every day");
    assert_eq!(counted, told);
    let txn = server.txn().await;
    let searches = day_search::Entity::find()
        .filter(day_search::Column::QueryKey.contains("buchungssoftware"))
        .all(txn.conn())
        .await
        .expect("searches");
    assert_eq!(searches.len(), 90);
    let stale = stale_day::Entity::find().count(txn.conn()).await;
    assert_eq!(stale.expect("marks"), 0);

    server
        .brand_company(serde_json::json!({ "name": "Nobody", "website": "https://nobody.test" }))
        .await;
    while !server.rebuilds().await.is_empty() {
        server.read_turn().await;
    }
    while server.count_turn().await {}
    let (counted, told) = server.named_both_ways(brand).await;
    assert_eq!(counted, told, "after a new name each day is counted again");
}

#[tokio::test]
async fn the_plan_counts_the_samples_that_never_asked() {
    let server = server_with_engine(Answering::new(false)).await;
    server.choose(&[choice("test-model", 7, true)]).await;
    assert!(server.plan_turn().await, "the plan comes back");
    server.host.clock().advance(Duration::hours(5));
    assert!(server.plan_turn().await, "its next turn finds late samples");
    while server.count_turn().await {}
    let txn = server.txn().await;
    let slots = slot::Entity::find()
        .filter(slot::Column::EngineId.eq(server.engine_id("test-model").await))
        .filter(slot::Column::State.eq(SlotState::Late))
        .all(txn.conn())
        .await
        .expect("slots");
    assert!(!slots.is_empty(), "samples nobody asked are late");
    let engine = server.engine_id("test-model").await;
    let missed: i32 = server
        .day_pairs()
        .await
        .iter()
        .filter(|one| one.engine_id == engine)
        .map(|one| one.not_checked)
        .sum();
    assert_eq!(usize::try_from(missed).unwrap_or_default(), slots.len());
}

#[tokio::test]
async fn a_day_marked_while_it_is_counted_stays_marked() {
    let server = server().await;
    let days = [day_of(TEST_NOW), day_of(TEST_NOW) - Duration::DAY];
    let txn = server.txn().await;
    mark_stale(&txn, &SystemIds, server.project, days, TEST_NOW)
        .await
        .expect("marked");
    let first = next_stale(&txn, server.project).await.expect("marks");
    let first = first.expect("the newest day");
    assert_eq!(first.day, days[0]);
    mark_stale(&txn, &SystemIds, server.project, [days[0]], TEST_NOW)
        .await
        .expect("marked anew");
    counted(&txn, &first).await.expect("counted");
    let again = next_stale(&txn, server.project).await.expect("marks");
    let again = again.expect("the day is still marked");
    assert_eq!(again.day, days[0]);
    counted(&txn, &again).await.expect("counted");
    let older = next_stale(&txn, server.project).await.expect("marks");
    assert_eq!(older.map(|one| one.day), Some(days[1]));
}
