// SPDX-License-Identifier: Apache-2.0
//! A series is saved, starts with one yes and goes mail by mail.

use ever_pinler_approvals_api::{Covers, Fingerprint, GoOn, People, approval_outdated};
use ever_pinler_people_api::{SnapshotId, snapshot_not_found};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{Bench, Change, Desk, Group, PEOPLE, code, group_of, mail, record, step, three_mails};
use crate::{
    MAX_SERIES_PAGE, RowOfPlan, SaveSeries, SeriesPeople, SeriesState, SeriesWait, Started, StepId,
    already_started, not_running, step_not_found,
};

/// A record has one series. It changes as often as its owner wants, and each change gives it another mark.
pub async fn saving(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let first = desk.save(&row, three_mails()).await;
    assert_eq!(first.missing, []);
    assert_eq!(desk.save(&row, three_mails()).await, first, "nothing new");

    let mut marks = vec![first.mark.clone()];
    let changed: [fn(&mut SaveSeries); 8] = [
        |asked| asked.mails[1].wait = Some(SeriesWait::Hours(49)),
        |asked| asked.mails[1].with = mail("d", 0).with,
        |asked| asked.mails[1].id = step("d"),
        |asked| asked.mails[1].asks_owner = true,
        |asked| asked.mails.swap(1, 2),
        |asked| asked.mails.truncate(2),
        |asked| asked.mails[1].group = group_of(&record(9), &step("b")),
        |asked| "Europe/Berlin".clone_into(&mut asked.time_zone),
    ];
    for change in changed {
        let mut asked = desk.wants(&row, three_mails());
        change(&mut asked);
        let saved = desk.ask_to_save(asked.clone()).await;
        let saved = saved.expect("an answer").expect("a series");
        assert_eq!(saved.automation, first.automation, "the same series");
        assert!(!marks.contains(&saved.mark), "another mark for {asked:?}");
        let now = desk.read(&row).await;
        assert_eq!(
            (now.automation, &now.mark, now.state),
            (saved.automation, &saved.mark, SeriesState::Draft)
        );
        let ids: Vec<&StepId> = now.mails.iter().map(|mail| &mail.id).collect();
        let expected: Vec<&StepId> = asked.mails.iter().map(|mail| &mail.id).collect();
        assert_eq!(ids, expected, "in their order");
        assert_eq!(now.people, SeriesPeople::default());
        marks.push(saved.mark);
    }
    // The same mails to the letter, with the groups too, so that only the record differs.
    let copy = SaveSeries {
        record: record(2),
        ..desk.wants(&row, three_mails())
    };
    let other = desk.ask_to_save(copy).await;
    let other = other.expect("an answer").expect("a series");
    assert_ne!(other.automation, first.automation);
    assert_ne!(
        other.mark, first.mark,
        "a yes to one record starts no other"
    );
    bench.rewrite(&desk.workspace, "text-a").await;
    let now = desk.read(&row).await.mark;
    assert!(!marks.contains(&now), "the words behind it changed");
    marks.push(now);
    bench.move_audience(&desk.workspace, "text-b").await;
    let now = desk.read(&row).await.mark;
    assert!(!marks.contains(&now), "a mail goes to others");
    marks.push(now);
    bench.change_sender(&desk.workspace, desk.project).await;
    let now = desk.read(&row).await.mark;
    assert!(!marks.contains(&now), "it comes from somebody else");
}

/// It starts once, with the yes to exactly what it is, and is never changed after that.
pub async fn starting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (row, other) = (record(1), record(2));
    let old = desk.save(&row, vec![mail("a", 1)]).await;
    let theirs = desk.save(&other, three_mails()).await;
    let saved = desk.save(&row, vec![mail("a", 1), mail("b", 48)]).await;
    let group = desk.group().await;
    let right = desk.covers(&row, &group, GoOn::All).await;
    for mark in [old.mark, theirs.mark, bench.mark(&json!("something"))] {
        let covers = Covers {
            plan: Some(mark),
            ..right.clone()
        };
        let refused = desk.start(desk.starts(&row, desk.yes_to(covers))).await;
        assert_eq!(refused, Ok(Err(approval_outdated())));
    }
    let nobody = Group {
        snapshot: SnapshotId(Uuid::nil()),
        ..group.clone()
    };
    let unknown = desk.yes(&row, &nobody, GoOn::All).await;
    let refused = desk.start(desk.starts(&row, unknown)).await;
    assert_eq!(refused, Ok(Err(snapshot_not_found())));
    assert_eq!(desk.read(&row).await.state, SeriesState::Draft);

    let expected = Started {
        automation: saved.automation,
        people: PEOPLE,
    };
    for _ in 0..2 {
        let yes = desk.yes_to(right.clone());
        let started = desk.start(desk.starts(&row, yes)).await;
        assert_eq!(started, Ok(Ok(expected)), "once and the same yes again");
        bench.pass(0).await;
        let now = desk.read(&row).await;
        assert_eq!(now.state, SeriesState::Running);
        let inside = SeriesPeople {
            came_in: PEOPLE,
            inside: PEOPLE,
            ..SeriesPeople::default()
        };
        assert_eq!(now.people, inside, "each of them once");
    }
    let second = desk.yes(&row, &desk.group().await, GoOn::All).await;
    let refused = desk.start(desk.starts(&row, second)).await;
    assert_eq!(refused, Ok(Err(already_started())));
    let refused = desk.ask_to_save(desk.wants(&row, three_mails())).await;
    assert_eq!(refused, Ok(Err(already_started())));
    assert_eq!(desk.read(&row).await.mark, saved.mark, "it is as it was");
    assert_eq!(desk.read(&other).await.state, SeriesState::Draft);
}

/// The mark alone is not enough. The yes names each text, the sender and as many people as there are. When a text changes
/// between the yes and the start, nothing starts.
pub async fn reading_the_first_yes(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    desk.save(&row, three_mails()).await;
    let group = desk.group().await;
    let right = desk.covers(&row, &group, GoOn::All).await;
    let other = bench.mark(&json!("something"));
    let with = |change: &dyn Fn(&mut Covers)| {
        let mut covers = right.clone();
        change(&mut covers);
        desk.starts(&row, desk.yes_to(covers))
    };
    let fewer = |covers: &mut Covers| {
        if let Some(People::Snapshot { count, .. }) = &mut covers.people {
            *count -= 1;
        }
    };
    let wrong = [
        (with(&|covers| covers.texts.truncate(2)), "a text less"),
        (
            with(&|covers| covers.texts[1] = other.clone()),
            "another text",
        ),
        (
            with(&|covers| covers.sender = Some(other.clone())),
            "another sender",
        ),
        (with(&|covers| covers.sender = None), "no sender"),
        (with(&fewer), "more people than anybody read"),
    ];
    for (asked, what) in wrong {
        let refused = desk.start(asked).await;
        assert_eq!(refused, Ok(Err(approval_outdated())), "{what}");
    }
    bench.rewrite(&desk.workspace, "text-b").await;
    let refused = desk.start(with(&|_| {})).await;
    assert_eq!(refused, Ok(Err(approval_outdated())), "other words by now");
    assert_eq!(desk.read(&row).await.state, SeriesState::Draft);
    desk.runs_for(&row, &group, GoOn::All).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0]);
}

/// A yes to a whole plan starts the series that is one row of it, and nothing that is not.
pub async fn standing_in_a_plan(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (row, other) = (record(1), record(2));
    let saved = desk.save(&row, three_mails()).await;
    let theirs = desk.save(&other, three_mails()).await;
    let group = desk.group().await;
    let right = desk.covers(&row, &group, GoOn::All).await;
    let made_of = |mark: &Fingerprint, day: &str| json!({ "mark": mark, "day": day });
    let mine = made_of(&saved.mark, "2026-03-02");
    let article = bench.mark(&json!("an article"));
    let rows = vec![article.clone(), bench.mark(&mine)];
    let start = |approved: &[Fingerprint], rows: &[Fingerprint], mine: &Value| {
        let covers = Covers {
            plan: Some(bench.mark(&json!(approved))),
            ..right.clone()
        };
        let in_plan = RowOfPlan {
            rows: rows.to_vec(),
            mine: mine.clone(),
        };
        let mut asked = desk.starts(&row, desk.yes_to(covers));
        asked.in_plan = Some(in_plan);
        asked
    };
    let of_theirs = made_of(&theirs.mark, "2026-03-02");
    let with_theirs = vec![article.clone(), bench.mark(&of_theirs)];
    let without = vec![article];
    let on_another_day = made_of(&saved.mark, "2026-03-03");
    let wrong = [
        (start(&with_theirs, &with_theirs, &of_theirs), "another row"),
        (start(&without, &rows, &mine), "rows nobody approved"),
        (start(&without, &without, &mine), "a row that is not there"),
        (start(&rows, &rows, &on_another_day), "a row that changed"),
    ];
    for (asked, what) in wrong {
        let refused = desk.start(asked).await;
        assert_eq!(refused, Ok(Err(approval_outdated())), "{what}");
    }
    let started = desk.start(start(&rows, &rows, &mine)).await;
    assert_eq!(started.map(|one| one.is_ok()), Ok(true));
}

/// Everybody goes mail by mail. However late it is, nobody gets two at once.
pub async fn going(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    desk.runs(&row, three_mails(), GoOn::All).await;
    let now = desk.read(&row).await;
    let waiting: Vec<(u32, u32, u32, bool)> = now
        .mails
        .iter()
        .map(|mail| {
            let has_a_time = mail.next_at.is_some();
            (mail.sent, mail.waiting, mail.to_come, has_a_time)
        })
        .collect();
    let expected = [
        (PEOPLE, 0, 0, false),
        (0, PEOPLE, 0, true),
        (0, 0, PEOPLE, false),
    ];
    assert_eq!(waiting, expected);
    bench.pass(47).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0], "an hour is left");
    bench.pass(1).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, PEOPLE, 0]);
    bench.pass(24).await;
    let now = desk.read(&row).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE; 3]);
    let through = SeriesPeople {
        came_in: PEOPLE,
        finished: PEOPLE,
        ..SeriesPeople::default()
    };
    assert_eq!((now.state, now.people), (SeriesState::Finished, through));

    let late = record(2);
    desk.runs(&late, three_mails(), GoOn::All).await;
    bench.pass(1000).await;
    assert_eq!(desk.sent(&late).await, [PEOPLE, PEOPLE, 0], "one at a time");
    bench.pass(23).await;
    assert_eq!(desk.sent(&late).await, [PEOPLE, PEOPLE, 0], "a whole wait");
    bench.pass(1).await;
    assert_eq!(desk.sent(&late).await, [PEOPLE; 3]);
}

/// A series that never started can be let go of. It starts again only when it is saved once more, with a yes from after that.
pub async fn dropping_a_draft(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let first = desk.save(&row, three_mails()).await;
    let group = desk.group().await;
    let yes = desk.yes(&row, &group, GoOn::All).await;
    for change in [Change::Pause, Change::GoOn] {
        let state = desk.change(&row, change).await;
        assert_eq!(state, Ok(SeriesState::Draft), "{change:?}");
    }
    let stopped = desk.change(&row, Change::Stop).await;
    assert_eq!(stopped, Ok(SeriesState::Stopped));
    let later = desk.yes(&row, &group, GoOn::All).await;
    for yes in [&yes, &later] {
        let refused = desk.start(desk.starts(&row, yes.clone())).await;
        assert_eq!(refused, Ok(Err(approval_outdated())), "stopped is stopped");
    }
    assert_eq!(desk.read(&row).await.state, SeriesState::Stopped);

    let again = desk.save(&row, three_mails()).await;
    assert_eq!(again.automation, first.automation);
    let refused = desk.start(desk.starts(&row, yes)).await;
    assert_eq!(refused, Ok(Err(approval_outdated())), "a yes from before");
    desk.runs_for(&row, &group, GoOn::All).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0]);
}

/// What is missing never keeps a series from being saved, and always from starting. What is wrong is said before anything
/// happens.
pub async fn refusing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let empty = desk.save(&row, Vec::new()).await;
    let group = desk.group().await;
    let yes = desk.yes(&row, &group, GoOn::All).await;
    let refused = desk.start(desk.starts(&row, yes)).await;
    let refused = refused.expect("an answer").expect_err("nothing to start");
    assert_eq!(refused.code, "validation_failed");
    assert_eq!(refused.message, "Check the automation.");
    let has = |missing: &[_], sentence: &str| {
        let mut all = missing.iter();
        all.any(|one: &ever_pinler_core::problem::FieldProblem| one.message == sentence)
    };
    for missing in [
        &refused.errors,
        &empty.missing,
        &desk.read(&row).await.missing,
    ] {
        assert!(has(missing, "Add a step."), "{missing:?}");
    }
    let mut mails = vec![mail("a", 0), mail("b", 2)];
    mails[0].with.clear();
    let missing = desk.save(&row, mails).await.missing;
    let too_close = "Put a wait of at least 20 hours between step 1 and step 2.";
    for sentence in ["Write the e-mail of step 1.", too_close] {
        assert!(has(&missing, sentence), "{missing:?}");
    }

    desk.save(&row, three_mails()).await;
    let early = desk.let_go(&row, "a", &group).await;
    assert_eq!(early, Err(not_running()), "nothing runs yet");
    let early = desk.leave_out(&row, "a").await;
    assert_eq!(early, Err(not_running()), "nothing runs yet");
    refusing_mistakes(&desk, &group).await;
    desk.runs_for(&row, &group, GoOn::AskEach).await;
    let mut unknown = desk.lets_go(&row, "b", &group).await;
    unknown.step = step("z");
    let refused = desk.ask_to_let_go(unknown).await;
    assert_eq!(refused, Err(step_not_found()));
    let refused = desk.leave_out(&row, "z").await;
    assert_eq!(refused, Err(step_not_found()));
}

/// What only a program can get wrong.
async fn refusing_mistakes<B: Bench>(desk: &Desk<'_, B>, group: &Group) {
    let row = record(1);
    let twice = desk.wants(&row, vec![mail("a", 0), mail("a", 24)]);
    assert_eq!(code(desk.ask_to_save(twice).await), "wrong_step");
    let mut one_group = desk.wants(&row, three_mails());
    one_group.mails[2].group = one_group.mails[0].group;
    assert_eq!(code(desk.ask_to_save(one_group).await), "wrong_group");
    let mut nowhere = desk.wants(&row, three_mails());
    "Nowhere/Land".clone_into(&mut nowhere.time_zone);
    assert_eq!(code(desk.ask_to_save(nowhere).await), "wrong_time_zone");
    for limit in [0, MAX_SERIES_PAGE + 1] {
        let refused = desk.ask_for_people(&row, None, limit).await;
        assert_eq!(code(refused), "wrong_limit");
    }
    let for_nobody = Covers {
        people: None,
        ..desk.covers(&row, group, GoOn::All).await
    };
    let asked = desk.starts(&row, desk.yes_to(for_nobody));
    assert_eq!(code(desk.start(asked).await), "wrong_people");
}
