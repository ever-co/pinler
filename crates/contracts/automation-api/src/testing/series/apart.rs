// SPDX-License-Identifier: Apache-2.0
//! A call that is undone, and the series of others.

use ever_pinler_approvals_api::GoOn;
use ever_pinler_people_api::snapshot_not_found;
use ever_pinler_test_utils::two_workspaces;

use super::{Bench, Change, Desk, Group, PEOPLE, asks, mail, record, three_mails};
use crate::{LetGo, SeriesState, StepStands, WhyLeftOut, automation_not_found};

/// Nothing stays of a call whose transaction is undone.
pub async fn undoing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let asked = desk.wants(&row, three_mails());
    let transaction = bench.begin(desk.workspace.id).await;
    let saved = desk.service.save(&desk.call, &transaction, asked).await;
    saved.expect("an answer").expect("a series");
    bench.undo(transaction).await;
    assert_eq!(desk.ask_to_read(&row).await, Err(automation_not_found()));

    let kept = desk.save(&row, three_mails()).await;
    let transaction = bench.begin(desk.workspace.id).await;
    let asked = desk.wants(&row, vec![mail("a", 0)]);
    let saved = desk.service.save(&desk.call, &transaction, asked).await;
    saved.expect("an answer").expect("a series");
    bench.undo(transaction).await;
    assert_eq!(desk.read(&row).await.mark, kept.mark);

    let group = desk.group().await;
    let yes = desk.yes(&row, &group, GoOn::AskEach).await;
    let transaction = bench.begin(desk.workspace.id).await;
    let asked = desk.starts(&row, yes.clone());
    let started = desk.service.start(&desk.call, &transaction, asked).await;
    started.expect("an answer").expect("it starts");
    bench.undo(transaction).await;
    bench.pass(0).await;
    let now = desk.read(&row).await;
    assert_eq!((now.state, now.people.came_in), (SeriesState::Draft, 0));

    let started = desk.start(desk.starts(&row, yes)).await;
    started.expect("an answer").expect("it starts");
    bench.pass(0).await;
    undoing_what_runs(&desk, &group).await;
}

/// The same for a series that runs: its pause, the end of it, its stop, and what its owner says about a mail.
async fn undoing_what_runs<B: Bench>(desk: &Desk<'_, B>, group: &Group) {
    let (bench, row) = (desk.bench, record(1));
    let undone = [
        (Change::Pause, SeriesState::Running),
        (Change::Stop, SeriesState::Running),
        (Change::GoOn, SeriesState::Paused),
    ];
    for (change, before) in undone {
        if before == SeriesState::Paused {
            let paused = desk.change(&row, Change::Pause).await;
            assert_eq!(paused, Ok(before));
        }
        let transaction = bench.begin(desk.workspace.id).await;
        let changed = desk.ask_to_change(&transaction, &row, change).await;
        assert_ne!(changed.map(|one| one.state), Ok(before), "{change:?}");
        bench.undo(transaction).await;
        assert_eq!(desk.read(&row).await.state, before, "{change:?}");
    }
    let runs = desk.change(&row, Change::GoOn).await;
    assert_eq!(runs, Ok(SeriesState::Running));

    let transaction = bench.begin(desk.workspace.id).await;
    let asked = desk.lets_go(&row, "b", group).await;
    let stands = desk.service.let_go(&desk.call, &transaction, asked).await;
    assert_eq!(stands, Ok(Ok(StepStands::Goes)));
    bench.undo(transaction).await;
    assert_eq!(desk.stands(&row).await[1], StepStands::Asks);

    let transaction = bench.begin(desk.workspace.id).await;
    let asked = desk.leaves_out(&row, "b", WhyLeftOut::ByOwner);
    let service = &desk.service;
    let left_out = service.leave_out(&desk.call, &transaction, asked).await;
    let stands = left_out.map(|one| one.map(|one| one.stands));
    assert_eq!(stands, Ok(Ok(StepStands::LeftOut)));
    bench.undo(transaction).await;
    let now = desk.read(&row).await;
    assert_eq!(now.mails[1].stands, StepStands::Asks);
    assert_eq!(now.mails[1].left_out_for, None);
}

/// Another project and another workspace find neither the series nor its people nor its events, and the same record there has
/// its own.
pub async fn keeping_apart(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let mails = vec![mail("a", 0), asks(mail("b", 24))];
    let group = desk.runs(&row, mails.clone(), GoOn::All).await;
    let running = desk.read(&row).await;
    let to_the_second = desk.lets_go(&row, "b", &group).await;
    let whole = desk.yes(&row, &group, GoOn::All).await;
    let [acme, birch] = two_workspaces();
    let other = bench.add_project(&acme).await;
    let theirs = bench.add_project(&birch).await;
    let places = [
        Desk::at(bench, acme, other),
        Desk::at(bench, birch.clone(), theirs),
        Desk::at(bench, birch.clone(), desk.project),
    ];
    let missing = automation_not_found();
    for place in &places {
        assert_eq!(place.ask_to_read(&row).await, Err(missing.clone()));
        let people = place.ask_for_people(&row, None, PEOPLE).await;
        assert_eq!(people, Ok(Err(missing.clone())));
        for change in [Change::Pause, Change::GoOn, Change::Stop] {
            let refused = place.change(&row, change).await;
            assert_eq!(refused, Err(missing.clone()), "{change:?}");
        }
        let asked = LetGo {
            project: place.project,
            ..to_the_second.clone()
        };
        assert_eq!(place.ask_to_let_go(asked).await, Err(missing.clone()));
        assert_eq!(place.leave_out(&row, "b").await, Err(missing.clone()));
        let refused = place.start(place.starts(&row, whole.clone())).await;
        assert_eq!(refused, Ok(Err(missing.clone())));
    }
    let [_, in_theirs, _] = &places;
    let own = in_theirs.save(&row, mails.clone()).await;
    assert_ne!(own.automation, running.automation, "a series of their own");
    let yes = in_theirs.yes(&row, &group, GoOn::All).await;
    let refused = in_theirs.start(in_theirs.starts(&row, yes)).await;
    assert_eq!(refused, Ok(Err(snapshot_not_found())), "people of others");
    bench.pass(0).await;
    assert_eq!(bench.told(&birch).await, []);
    assert_eq!(bench.asked(&birch).await, []);
    assert_eq!(bench.told(&desk.workspace).await.len(), 1);
    let now = desk.read(&row).await;
    assert_eq!(
        (now.state, now.automation),
        (SeriesState::Running, running.automation)
    );
    assert_eq!(desk.stands(&row).await[1], StepStands::Asks);
}
