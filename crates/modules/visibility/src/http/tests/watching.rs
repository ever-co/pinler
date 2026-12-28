// SPDX-License-Identifier: Apache-2.0
//! The daily look at the figures: a clear fall is told once until it is over, and so is a prompt that leads to
//! competitors only.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::{Method, StatusCode};
use ever_pinler_core::clock::Clock as _;
use ever_pinler_core::id::SystemIds;
use ever_pinler_jobs::{JobError, JobHandler as _};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::ActiveValue::Set;
use sea_orm::IntoActiveModel as _;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, Query};
use time::{Date, Duration};

use super::imports::{DAYS, first_day, ninety_days_imported};
use super::notices::told;
use super::sampling::job;
use super::{Server, server, the_brand};
use crate::VisibilityModule;
use crate::domain::caps::{day_of, next_day};
use crate::domain::days::{CompanyDay, Counts, DomainDay, Pair, PairDay};
use crate::events::{ContentGapsFound, NewCompanies, VisibilityDropped, WeekSummed};
use crate::store::days::{Writing, write};
use crate::store::names_seen::{first_days, note};
use crate::store::notices;
use crate::tables::answers::{answer, citation};
use crate::tables::judged::name_seen;
use crate::tables::kinds::NoticeKind;
use crate::watching::{WATCH, WatchFigures};
use crate::weekly::{named_first, week_ended};

const RIVAL_SITE: &str = "glow.example.com";

impl Server {
    /// The daily look, as its job runs it: whether it looks again.
    async fn watch_turn(&self) -> bool {
        let cx = self.host.context(&VisibilityModule);
        match WatchFigures.run(&cx, &job(WATCH, self.project)).await {
            Ok(()) => false,
            Err(JobError::NotNow { .. }) => true,
            Err(error) => panic!("a look at the figures failed: {error}"),
        }
    }

    /// Notes that an answer of this day set a name apart.
    pub(super) async fn notes_name(&self, name: &str, day: Date) {
        let txn = self.txn().await;
        let names = BTreeMap::from([(name.to_owned(), day)]);
        let now = self.host.clock().now();
        let noted = note(&txn, &SystemIds, self.project, names, now).await;
        noted.expect("noted");
        txn.commit().await.expect("committed");
    }

    /// Counts a day of three countries: ten answers each, so many of them naming the company, each citing the domain.
    async fn count_as(&self, day: Date, company: Uuid, named: i32, cites: Option<&str>) {
        let same = ["US", "DE", "FR"].map(|country| (country, named));
        self.count_by_country(day, company, &same, cites).await;
    }

    /// Counts two weeks for the brand: eight of ten answers name it in the first one, so many in the one up to this day.
    async fn count_two_weeks(&self, last: Date, brand: Uuid, named: i32) {
        for back in 0..14 {
            let named = if back < 7 { named } else { 8 };
            self.count_as(last - Duration::days(back), brand, named, None)
                .await;
        }
    }

    /// Counts a day: ten answers in each country, with how many of them name the company.
    async fn count_by_country(
        &self,
        day: Date,
        company: Uuid,
        countries: &[(&str, i32)],
        cites: Option<&str>,
    ) {
        let txn = self.txn().await;
        let mut counts = Counts::default();
        for (country, named) in countries {
            let pair = Pair {
                prompt: self.setup.prompt,
                engine: self.setup.engine,
                country: (*country).to_owned(),
            };
            let answered = PairDay {
                planned: 10,
                answered: 10,
                ..PairDay::default()
            };
            counts.pairs.insert(pair.clone(), answered);
            let naming = CompanyDay {
                named: *named,
                ..CompanyDay::default()
            };
            counts.companies.insert((pair.clone(), company), naming);
            counts.reads.insert((pair.clone(), company), 10);
            if let Some(domain) = cites {
                let of_domain = DomainDay {
                    citations: 10,
                    answers: 10,
                    place_sum: 10,
                    ..DomainDay::default()
                };
                counts.domains.insert((pair, domain.to_owned()), of_domain);
            }
        }
        let to = Writing {
            txn: &txn,
            ids: &SystemIds,
            project: self.project,
            day,
            now: TEST_NOW,
        };
        write(&to, counts).await.expect("counts");
        txn.commit().await.expect("committed");
    }
}

#[tokio::test]
async fn a_clear_fall_is_told_once_until_three_days_went_without_it() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    server.read_turn().await;
    while server.count_turn().await {}
    assert!(!server.watch_turn().await, "without an answer it ends");
    let last = day_of(TEST_NOW) - Duration::DAY;
    server.count_two_weeks(last, brand, 2).await;
    for _ in 0..2 {
        assert!(server.watch_turn().await, "it looks again tomorrow");
    }
    let events = told::<VisibilityDropped>(&server);
    assert_eq!(events.len(), 1, "a fall is told once");
    let event = &events[0];
    assert!(
        (event.before - 0.8).abs() < 1e-9 && (event.now - 0.2).abs() < 1e-9,
        "{event:?}"
    );
    assert_eq!(
        (event.answers, event.through.clone()),
        (210, last.to_string())
    );

    // How many answers name the brand in the last week as each next day sees it, and how many falls were told by then.
    let days = [(8, 1), (8, 1), (2, 1), (8, 1), (8, 1), (8, 1), (2, 2)];
    for (named, falls) in days {
        server.host.clock().advance(Duration::DAY);
        let last = day_of(server.host.clock().now()) - Duration::DAY;
        server.count_two_weeks(last, brand, named).await;
        server.watch_turn().await;
        assert_eq!(
            told::<VisibilityDropped>(&server).len(),
            falls,
            "two days without it are the same fall, three end it: {last}"
        );
    }
}

#[tokio::test]
async fn a_prompt_asked_since_is_no_fall() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    while server.count_turn().await {}
    let last = day_of(TEST_NOW) - Duration::DAY;
    let asked = [("US", 8), ("DE", 8), ("FR", 8)];
    let since = [("US", 8), ("DE", 8), ("FR", 8), ("ES", 0), ("IT", 0)];
    for back in 0..14 {
        let countries = if back < 7 { &since[..] } else { &asked[..] };
        server
            .count_by_country(last - Duration::days(back), brand, countries, None)
            .await;
    }
    assert!(server.watch_turn().await);
    let path = format!("/overview?from={}&to={last}", last - Duration::days(6));
    let (status, shown) = server.send(&server.owner, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    let own = &shown["companies"][0]["visibility"];
    assert_eq!(own["changed"], true, "the whole figure fell: {own}");
    assert!(
        told::<VisibilityDropped>(&server).is_empty(),
        "where it was asked before, as many name it"
    );
}

#[tokio::test]
async fn a_fall_is_looked_for_once_the_answers_of_these_days_are_read() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    server.read_turn().await;
    while server.count_turn().await {}
    let last = day_of(TEST_NOW) - Duration::DAY;
    server.count_two_weeks(last, brand, 2).await;
    let noon = last.midnight().assume_utc() + Duration::hours(12);
    let texts = ["A made-up answer.".to_owned()];
    server.store_answers(&texts, noon).await;
    assert!(server.watch_turn().await, "it waits");
    assert!(
        told::<VisibilityDropped>(&server).is_empty(),
        "an answer of yesterday is not read yet"
    );
    server.read_turn().await;
    while server.count_turn().await {}
    server.watch_turn().await;
    assert_eq!(told::<VisibilityDropped>(&server).len(), 1);
}

#[tokio::test]
async fn a_paused_project_whose_answers_wait_is_looked_at_once_a_day() {
    let server = server().await;
    server.brand_company(the_brand()).await;
    server.read_turn().await;
    while server.count_turn().await {}
    let noon = day_of(TEST_NOW).midnight().assume_utc() - Duration::hours(12);
    let texts = ["A made-up answer.".to_owned()];
    server.store_answers(&texts, noon).await;
    let waits = async || {
        let cx = server.host.context(&VisibilityModule);
        match WatchFigures.run(&cx, &job(WATCH, server.project)).await {
            Err(JobError::NotNow { wait, .. }) => wait,
            other => panic!("the look did not wait: {other:?}"),
        }
    };
    let soon = std::time::Duration::from_mins(2);
    assert_eq!(waits().await, soon, "it is read within minutes");
    server.turn("pause").await;
    let tomorrow = next_day(TEST_NOW) - TEST_NOW;
    assert_eq!(waits().await, tomorrow.unsigned_abs());
    server.turn("resume").await;
    assert_eq!(waits().await, soon);
}

#[tokio::test]
async fn a_new_content_gap_is_told_once() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    let rival = server.competitor("Glow Desk").await;
    while server.count_turn().await {}
    let last = day_of(TEST_NOW) - Duration::DAY;
    server.count_as(last, brand, 5, Some(RIVAL_SITE)).await;
    server.watch_turn().await;
    assert!(
        told::<ContentGapsFound>(&server).is_empty(),
        "nobody has that domain"
    );
    let (status, said) = server.mark(RIVAL_SITE, Some(rival)).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
    for _ in 0..2 {
        server.watch_turn().await;
    }
    let events = told::<ContentGapsFound>(&server);
    let expected = ContentGapsFound {
        project: server.project,
        count: 1,
        prompts: vec![server.setup.prompt],
    };
    assert_eq!(events, [expected]);
}

#[tokio::test]
async fn a_week_is_told_once_with_the_figures_of_the_overview() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    while server.count_turn().await {}
    // The clock stands on a Monday.
    let last = day_of(TEST_NOW) - Duration::DAY;
    for back in 0..14 {
        let named = if back < 7 { 2 } else { 8 };
        server
            .count_as(last - Duration::days(back), brand, named, None)
            .await;
    }
    for _ in 0..2 {
        assert!(server.watch_turn().await, "it looks again tomorrow");
    }
    let told = told::<WeekSummed>(&server);
    assert_eq!(told.len(), 1, "a week is told once");
    let told = serde_json::to_value(&told[0]).expect("json");
    let monday = last - Duration::days(6);
    let path = format!("/overview?from={monday}&to={last}");
    let (status, shown) = server.send(&server.owner, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    let own = &shown["companies"][0];
    for figure in ["visibility", "shareOfVoice", "position", "tone"] {
        for part in ["value", "before", "answers", "few", "changed"] {
            assert_eq!(told[figure][part], own[figure][part], "{figure} {part}");
        }
    }
    assert_eq!(told["visibility"]["changed"], true, "{told}");
    assert_eq!(told["answers"], shown["period"]["answered"]);
    assert_eq!(told["moves"][0]["value"], own["byEngine"][0]["value"]);
}

#[tokio::test]
async fn a_company_is_new_when_no_answer_named_it_since_the_notes_began() {
    let (_, server, _) = ninety_days_imported().await;
    let week = week_ended(first_day().date() + Duration::days(DAYS - 1));
    let begins = week.from.midnight().assume_utc();
    let txn = server.txn().await;
    let conn = txn.conn();
    let known = "1. **Cedar Suite**: a calendar\n2. **Pricing**: from 20";
    let early = "1. **Cedar Suite**: a calendar\n2. **Elm Rooms**: rooms";
    let more =
        "1. **Cedar Suite**: a calendar\n2. **Elm Rooms**: rooms\n3. **Maple Desk**: reminders";
    let one = answer::Entity::find()
        .filter(answer::Column::AskedAt.lt(begins - Duration::days(50)))
        .one(conn)
        .await;
    let one = one.expect("answers").expect("an early answer").id;
    for (text, which) in [
        (known, answer::Column::AskedAt.lt(begins)),
        (early, answer::Column::Id.eq(one)),
        (more, answer::Column::AskedAt.gte(begins)),
    ] {
        let written = answer::Entity::update_many()
            .col_expr(answer::Column::Text, Expr::value(text))
            .filter(which)
            .exec(conn)
            .await;
        written.expect("the text of the answers");
    }
    let of_the_week = Query::select()
        .column(answer::Column::Id)
        .from(answer::Entity)
        .and_where(answer::Column::AskedAt.gte(begins))
        .to_owned();
    let cited = citation::Entity::find()
        .filter(citation::Column::AnswerId.in_subquery(of_the_week))
        .all(conn)
        .await;
    let sites = [
        "cedar-suite.example",
        "elm-rooms.example",
        "maple-desk.example",
    ];
    for (one, site) in cited
        .expect("citations")
        .into_iter()
        .zip(sites.iter().cycle())
    {
        let mut row = one.into_active_model();
        row.domain = Set((*site).to_owned());
        row.update(conn).await.expect("a cited site");
    }
    txn.commit().await.expect("committed");
    server.brand_company(the_brand()).await;
    while !server.rebuilds().await.is_empty() {
        server.read_turn().await;
    }
    while server.count_turn().await {}

    let new = async || {
        let txn = server.txn().await;
        let new = named_first(&txn, server.project, week).await;
        new.expect("read")
    };
    assert_eq!(new().await, None, "the notes began today");
    let begun = async |day: Date| {
        let txn = server.txn().await;
        let begun = name_seen::Entity::update_many()
            .col_expr(
                name_seen::Column::CreatedAt,
                Expr::value(day.midnight().assume_utc()),
            )
            .exec(txn.conn())
            .await;
        assert!(begun.expect("the notes").rows_affected >= 3);
        txn.commit().await.expect("committed");
    };
    begun(week.from - Duration::days(28)).await;
    assert_eq!(new().await, None, "four weeks but for a day");
    begun(week.from - Duration::days(29)).await;
    let since = week.from - Duration::days(28);
    let expected = NewCompanies {
        count: 1,
        since: since.to_string(),
    };
    assert_eq!(
        new().await,
        Some(expected),
        "Maple Desk alone: one answer named Elm Rooms long before"
    );
}

#[tokio::test]
async fn a_name_keeps_the_first_of_its_days() {
    let server = server().await;
    let today = day_of(TEST_NOW);
    for back in [3, 8, 5] {
        server
            .notes_name("maple desk", today - Duration::days(back))
            .await;
    }
    let txn = server.txn().await;
    let names = vec!["maple desk".to_owned(), "elm rooms".to_owned()];
    let known = first_days(&txn, server.project, names).await;
    let expected = BTreeMap::from([("maple desk".to_owned(), today - Duration::days(8))]);
    assert_eq!(known.expect("the notes"), expected);
}

#[tokio::test]
async fn a_week_that_cannot_be_read_takes_no_other_alert_with_it() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    while server.count_turn().await {}
    let last = day_of(TEST_NOW) - Duration::DAY;
    for back in 0..14 {
        let named = if back < 7 { 2 } else { 8 };
        server
            .count_as(last - Duration::days(back), brand, named, None)
            .await;
    }
    let owner = server.database.owner().await.txn().await;
    let owner = owner.expect("a transaction");
    let broken = "ALTER TABLE visibility_names_seen RENAME COLUMN created_at TO noted_at";
    let done = owner.conn().execute_unprepared(broken).await;
    done.expect("a table that cannot be read");
    owner.commit().await.expect("committed");
    let cx = server.host.context(&VisibilityModule);
    let looked = WatchFigures.run(&cx, &job(WATCH, server.project)).await;
    assert!(!matches!(looked, Ok(()) | Err(JobError::NotNow { .. })));
    let txn = server.txn().await;
    let kept = async |kind| notices::told(&txn, server.project, kind).await;
    let fall = kept(NoticeKind::Drop).await.expect("what was told");
    assert_eq!(fall, BTreeSet::from([brand]), "the fall stays told");
    let week = kept(NoticeKind::Week).await.expect("what was told");
    assert!(week.is_empty(), "the week is told later");
}
