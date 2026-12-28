// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `attribution.goals@1` holds to. The fake and the module run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn the_numbers_are_those_worked_out_by_hand() {
//!     conformance::goals(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! The project is the one of `fixtures/acme.json`, and what it comes to stands in `fixtures/acme-numbers.json`.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::Call;
use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{call_in, two_workspaces};
use time::Duration;
use time::macros::{date, datetime};

use super::made_up::{
    MadeUp, PROJECT, goal_id, group_id, person, record, result_id, snapshot_id, version,
};
use super::numbers::{Numbers, OfMail, OfRecords};
use crate::figures::{
    About, AskGroups, AskReached, AskRecords, ComeAfter, DayFigure, RecordAnswer, RecordFigures,
    RecordTold, Verdict,
};
use crate::goal::{Goal, GoalState, Health};
use crate::goals::Goals;
use crate::refusals::{goal_not_found, no_project_goal, not_measured, people_not_kept};
use crate::told::{AskWays, Sums};

/// What the suite needs of the service it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service under test, at noon UTC of the day of the made-up project.
    fn service(&self) -> Arc<dyn Goals>;

    /// Puts the made-up project [`PROJECT`] into this workspace: its goals, its results as they are given, who got which
    /// mail, and the people who were fixed.
    async fn seed(&self, workspace: &Workspace, made: &MadeUp);
}

/// Runs the whole suite.
pub async fn goals(bench: &dyn Bench) {
    let [acme, birch] = two_workspaces();
    bench.seed(&acme, &MadeUp::acme()).await;
    let service = bench.service();
    let (call, numbers) = (call_in(&acme), Numbers::acme());
    the_goals_say_how_far_they_are(&*service, &call, &numbers).await;
    every_result_stands_in_one_row(&*service, &call, &numbers).await;
    a_mail_says_what_came_of_it(&*service, &call, &numbers).await;
    a_record_nobody_knows_says_so(&*service, &call).await;
    because_of_it_needs_two_groups(&*service, &call, &numbers).await;
    who_reached_it_is_told_in_order(&*service, &call).await;
    what_nobody_counts_is_no_zero(&*service, &call).await;
    a_question_that_is_none_is_refused(&*service, &call).await;
    another_workspace_finds_nothing(&*service, &call_in(&birch)).await;
}

async fn the_goals_say_how_far_they_are(service: &dyn Goals, call: &Call, numbers: &Numbers) {
    let goals = service.list(call, PROJECT).await.expect("an answer");
    let found: Vec<_> = goals.iter().map(|goal| goal.id).collect();
    let expected: Vec<_> = numbers.goals.iter().map(|one| goal_id(one.goal)).collect();
    let mut sorted = (found.clone(), expected.clone());
    sorted.0.sort_unstable();
    sorted.1.sort_unstable();
    assert_eq!(sorted.0, sorted.1, "every goal of the project");
    assert_eq!(found[0], expected[0], "its own goal is the first");
    let is_hidden = |goal: &Goal| goal.state == GoalState::Hidden;
    assert!(
        goals.is_sorted_by_key(is_hidden),
        "the hidden ones are the last"
    );

    for expected in &numbers.goals {
        let id = goal_id(expected.goal);
        let goal = goals.iter().find(|goal| goal.id == id).expect("the goal");
        let what = &goal.what;
        assert_eq!(goal.problems(), [] as [&str; 0], "{what}");
        assert_eq!(goal.so_far.value(), expected.so_far, "{what}, so far");
        assert_eq!(goal.last_week.value(), expected.last_week, "{what}, 7 days");
        assert_eq!(goal.last_at, expected.last_at, "{what}, the last one");
    }
    let own = service.project_goal(call, PROJECT).await;
    assert_eq!(own.expect("an answer").as_ref(), goals.first());
}

async fn every_result_stands_in_one_row(service: &dyn Goals, call: &Call, numbers: &Numbers) {
    for expected in &numbers.ways {
        let asked = AskWays {
            project: PROJECT,
            goal: Some(goal_id(expected.goal)),
            first: expected.first,
            last: expected.last,
        };
        let told = service.ways(call, asked).await.expect("an answer");
        let told = told.expect("the ways");
        let place = format!("goal {} from {}", expected.goal, expected.first);
        assert_eq!(told.problems(), [] as [&str; 0], "{place}");
        assert_eq!((told.first, told.last), (expected.first, expected.last));
        assert_eq!(told.ways.len(), expected.rows.len(), "{place}");
        for expected in &expected.rows {
            let row = told.ways.iter().find(|row| row.way == expected.way);
            let row = row.unwrap_or_else(|| panic!("{place}: no {}", expected.way));
            let place = format!("{place}, {}", expected.way);
            assert_eq!(row.came_from, expected.sums(), "{place}");
            let after = expected
                .after
                .map_or(ComeAfter::NobodyCanKnow, ComeAfter::People);
            assert_eq!(row.came_after, after, "{place}");
        }
        assert_eq!(told.not_known.sums, expected.not_known.sums(), "{place}");
        let reasons = told.not_known.reasons.iter();
        let reasons = reasons.map(|one| (one.why, one.results)).collect();
        assert_eq!(expected.reasons, reasons, "{place}");
        assert_eq!(told.all, expected.all.sums(), "{place}");
    }
    let before = AskWays {
        project: PROJECT,
        goal: None,
        first: date!(2025 - 12 - 01),
        last: date!(2026 - 03 - 02),
    };
    let told = service.ways(call, before).await.expect("an answer");
    let told = told.expect("the goal of the project");
    assert_eq!(told.goal, goal_id(1));
    let since = date!(2026 - 01 - 01);
    assert_eq!(told.first, since, "nothing was counted before the goal");
}

fn figures(expected: &OfMail) -> RecordFigures {
    let day = |(day, results): (&String, &u64)| {
        let written = serde_json::json!({ "day": day, "results": results });
        serde_json::from_value::<DayFigure>(written).expect("a day")
    };
    RecordFigures {
        came_from: expected.sums(),
        people: expected.people,
        came_after: ComeAfter::People(expected.after),
        reached: Some(expected.reached),
        since: expected.since,
        days: expected.days.iter().map(day).collect(),
    }
}

fn question(expected: &OfRecords, about: impl Fn(u32) -> About) -> AskRecords {
    AskRecords {
        project: PROJECT,
        goal: Some(goal_id(expected.goal)),
        about: expected.mails.iter().copied().map(about).collect(),
        people: expected.people.map(snapshot_id),
        tag: expected.tag.clone(),
        until: expected.until,
        by_day: expected.told.iter().any(|told| !told.days.is_empty()),
    }
}

async fn a_mail_says_what_came_of_it(service: &dyn Goals, call: &Call, numbers: &Numbers) {
    let kinds: [fn(u32) -> About; 3] = [
        |mail| About::Record(record(mail)),
        |mail| About::Group(group_id(mail)),
        |mail| About::Version(version(mail)),
    ];
    for expected in &numbers.records {
        for about in kinds {
            let asked = question(expected, about);
            let told = service.of_records(call, asked.clone()).await;
            let told = told.expect("an answer").expect("what came of them");
            assert_eq!(told.goal, goal_id(expected.goal));
            let of_mails = asked.about.iter().zip(&expected.told);
            let records: Vec<_> = of_mails
                .map(|(about, expected)| RecordTold {
                    about: about.clone(),
                    told: RecordAnswer::Counted(figures(expected)),
                })
                .collect();
            assert_eq!(told.records, records);
            let sums = |count: &Option<super::numbers::Count>| -> Option<Sums> {
                count.as_ref().map(super::numbers::Count::sums)
            };
            assert_eq!(told.by_tag, sums(&expected.by_tag), "{asked:?}");
            assert_eq!(told.by_others, sums(&expected.by_others), "{asked:?}");
        }
    }
    let gone = AskRecords {
        people: Some(snapshot_id(99)),
        ..question(&numbers.records[0], kinds[0])
    };
    let refused = service.of_records(call, gone).await.expect("an answer");
    assert_eq!(refused, Err(people_not_kept()));
}

fn about_one(goal: Option<u32>, mail: u32) -> AskRecords {
    AskRecords {
        project: PROJECT,
        goal: goal.map(goal_id),
        about: vec![About::Record(record(mail))],
        people: None,
        tag: None,
        until: None,
        by_day: false,
    }
}

async fn a_record_nobody_knows_says_so(service: &dyn Goals, call: &Call) {
    let told = service.of_records(call, about_one(None, 99)).await;
    let told = told.expect("an answer").expect("what came of it");
    let RecordAnswer::Counted(figures) = &told.records[0].told else {
        panic!("the goal is counted: {told:?}");
    };
    assert_eq!(figures.came_from, Sums::default());
    assert_eq!(figures.came_after, ComeAfter::NobodyCanKnow);
    assert_eq!(figures.reached, None, "nobody knows who got it");
}

async fn because_of_it_needs_two_groups(service: &dyn Goals, call: &Call, numbers: &Numbers) {
    let asked = |got: u32, left_out: u32, to| AskGroups {
        project: PROJECT,
        goal: Some(goal_id(5)),
        got: snapshot_id(got),
        left_out: snapshot_id(left_out),
        from: date!(2026 - 02 - 10),
        to,
    };
    let february = date!(2026 - 02 - 28);
    let mut verdicts = Vec::new();
    for expected in &numbers.groups {
        let groups = asked(expected.got, expected.left_out, february);
        let told = service.of_groups(call, groups).await.expect("an answer");
        let told = told.expect("the groups");
        assert_eq!(told.goal, goal_id(expected.goal));
        assert!(told.is_sound(), "{told:?}");
        assert_eq!([told.got.people, told.left_out.people], expected.people);
        assert_eq!([told.got.reached, told.left_out.reached], expected.reached);
        verdicts.push(told.verdict);
    }
    let made = MadeUp::acme().verdicts;
    let expected: Vec<_> = made.iter().map(|one| one.verdict).collect();
    assert_eq!(verdicts, expected);

    let runs = asked(2, 3, date!(2026 - 03 - 02));
    let runs = service.of_groups(call, runs).await.expect("an answer");
    assert_eq!(runs.expect("the groups").verdict, Verdict::NotOver);
    let gone = asked(2, 99, february);
    let gone = service.of_groups(call, gone).await.expect("an answer");
    assert_eq!(gone, Err(people_not_kept()));
}

async fn who_reached_it_is_told_in_order(service: &dyn Goals, call: &Call) {
    let asked = |since| AskReached {
        project: PROJECT,
        goal: None,
        contacts: [60, 3, 10, 21, 400, 999].map(person).to_vec(),
        since,
    };
    let reached = async |since| {
        let told = service.reached_by(call, asked(since)).await;
        let told = told.expect("an answer").expect("who reached it");
        let told = told.iter().map(|one| (one.contact, one.result));
        told.collect::<Vec<_>>()
    };
    let one = |who, result| (person(who), result_id(result));
    let all = reached(datetime!(2026-01-01 00:00 UTC)).await;
    let expected = [one(3, 1), one(21, 3), one(60, 13)];
    assert_eq!(all, expected, "10 had a result that was taken back");
    let later = reached(datetime!(2026-01-14 10:00 UTC) + Duration::SECOND).await;
    assert_eq!(
        later,
        expected[1..],
        "what 3 did again counts no second time"
    );
    let same = reached(datetime!(2026-02-10 10:00 UTC)).await;
    assert_eq!(same, expected[1..], "the moment itself counts");
}

async fn what_nobody_counts_is_no_zero(service: &dyn Goals, call: &Call) {
    let days = Some(goal_id(3));
    let goals = service.list(call, PROJECT).await.expect("an answer");
    let goal = goals.iter().find(|goal| Some(goal.id) == days);
    let Health::NotMeasured(why) = &goal.expect("the goal").health else {
        panic!("somebody counts it: {goal:?}");
    };
    let refused = not_measured(why);

    let told = service.of_records(call, about_one(Some(3), 1)).await;
    let told = told.expect("an answer").expect("what came of it");
    assert!(
        matches!(&told.records[0].told, RecordAnswer::NotMeasured(_)),
        "{told:?}"
    );
    let ways = AskWays {
        project: PROJECT,
        goal: days,
        first: date!(2026 - 02 - 01),
        last: date!(2026 - 02 - 28),
    };
    let ways = service.ways(call, ways).await.expect("an answer");
    assert_eq!(ways, Err(refused.clone()));
    let reached = AskReached {
        project: PROJECT,
        goal: days,
        contacts: vec![person(3)],
        since: datetime!(2026-01-01 00:00 UTC),
    };
    let reached = service.reached_by(call, reached).await.expect("an answer");
    assert_eq!(reached, Err(refused));
}

async fn a_question_that_is_none_is_refused(service: &dyn Goals, call: &Call) {
    let mut twice = about_one(None, 1);
    twice.about.push(About::Record(record(1)));
    let refused = service.of_records(call, twice).await;
    assert_eq!(refused.expect_err("refused").code, "wrong_question");
    let backwards = AskWays {
        project: PROJECT,
        goal: None,
        first: date!(2026 - 02 - 28),
        last: date!(2026 - 02 - 01),
    };
    let refused = service.ways(call, backwards).await;
    assert_eq!(refused.expect_err("refused").code, "wrong_days");
    let unknown = service.of_records(call, about_one(Some(77), 1)).await;
    assert_eq!(unknown.expect("an answer"), Err(goal_not_found()));
}

async fn another_workspace_finds_nothing(service: &dyn Goals, call: &Call) {
    let none = service.list(call, PROJECT).await.expect("an answer");
    assert_eq!(none, []);
    let none = service.project_goal(call, PROJECT).await;
    assert_eq!(none.expect("an answer"), None);
    let known = service.of_records(call, about_one(Some(1), 1)).await;
    assert_eq!(known.expect("an answer"), Err(goal_not_found()));
    let own = service.of_records(call, about_one(None, 1)).await;
    assert_eq!(own.expect("an answer"), Err(no_project_goal()));
    let ways = |project: ProjectId| AskWays {
        project,
        goal: Some(goal_id(1)),
        first: date!(2026 - 02 - 01),
        last: date!(2026 - 02 - 28),
    };
    let ways = service.ways(call, ways(PROJECT)).await;
    assert_eq!(ways.expect("an answer"), Err(goal_not_found()));
    let groups = AskGroups {
        project: PROJECT,
        goal: Some(goal_id(5)),
        got: snapshot_id(2),
        left_out: snapshot_id(3),
        from: date!(2026 - 02 - 10),
        to: date!(2026 - 02 - 28),
    };
    let groups = service.of_groups(call, groups).await;
    assert_eq!(groups.expect("an answer"), Err(goal_not_found()));
    let reached = AskReached {
        project: PROJECT,
        goal: Some(goal_id(1)),
        contacts: vec![person(3)],
        since: datetime!(2026-01-01 00:00 UTC),
    };
    let reached = service.reached_by(call, reached).await;
    assert_eq!(reached.expect("an answer"), Err(goal_not_found()));
}
