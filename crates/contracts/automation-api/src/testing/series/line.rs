// SPDX-License-Identifier: Apache-2.0
//! A pause, its end and a stop, and what becomes of the mails that are queued.

use ever_pinler_approvals_api::GoOn;
use ever_pinler_test_utils::TEST_NOW;

use super::{Bench, Change, Desk, Group, PEOPLE, mail, record, three_mails};
use crate::{SeriesMail, SeriesState, StepStands, WhyLeftOut, already_started, not_running};

/// In a pause nobody goes on, and time passes. What fell due meanwhile does not go all at once.
pub async fn pausing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    desk.runs(&row, three_mails(), GoOn::All).await;
    for _ in 0..2 {
        let paused = desk.change(&row, Change::Pause).await;
        assert_eq!(paused, Ok(SeriesState::Paused));
    }
    let paused = desk.read(&row).await.paused.expect("why it is paused");
    assert_eq!((&*paused.code, paused.at), ("by-hand", TEST_NOW));
    assert_ne!(paused.why, "");
    bench.pass(100).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0]);
    let now = desk.read(&row).await;
    assert_eq!(
        (now.state, now.people.inside),
        (SeriesState::Paused, PEOPLE)
    );
    for _ in 0..2 {
        let runs = desk.change(&row, Change::GoOn).await;
        assert_eq!(runs, Ok(SeriesState::Running));
    }
    assert_eq!(desk.read(&row).await.paused, None);
    bench.pass(1).await;
    let sent = desk.sent(&row).await;
    assert_eq!(sent, [PEOPLE, PEOPLE, 0], "its time came in the pause");
    bench.pass(19).await;
    let sent = desk.sent(&row).await;
    assert_eq!(sent, [PEOPLE, PEOPLE, 0], "not two within 20 hours");

    let short = record(2);
    desk.runs(&short, vec![mail("a", 0)], GoOn::All).await;
    for change in [Change::Pause, Change::GoOn, Change::Stop] {
        let state = desk.change(&short, change).await;
        assert_eq!(state, Ok(SeriesState::Finished), "{change:?}");
    }
}

/// A series that ran and was stopped never runs again: not with the same yes, not with a new one, and nobody saves it.
pub async fn stopping_for_good(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    desk.save(&row, three_mails()).await;
    let group = desk.group().await;
    let yes = desk.yes(&row, &group, GoOn::All).await;
    let started = desk.start(desk.starts(&row, yes.clone())).await;
    started.expect("an answer").expect("it starts");
    bench.pass(0).await;
    let to_a_mail = desk.lets_go(&row, "b", &group).await;
    for change in [Change::Stop, Change::Stop, Change::GoOn, Change::Pause] {
        let state = desk.change(&row, change).await;
        assert_eq!(state, Ok(SeriesState::Stopped), "{change:?}");
    }
    let again = desk.start(desk.starts(&row, yes)).await;
    again.expect("an answer").expect("what it said before");
    let new = desk.yes(&row, &group, GoOn::AskEach).await;
    let refused = desk.start(desk.starts(&row, new)).await;
    assert_eq!(refused, Ok(Err(already_started())));
    let refused = desk.ask_to_save(desk.wants(&row, three_mails())).await;
    assert_eq!(refused, Ok(Err(already_started())));
    let refused = desk.ask_to_let_go(to_a_mail).await;
    assert_eq!(refused, Err(not_running()));
    assert_eq!(desk.leave_out(&row, "b").await, Err(not_running()));

    bench.pass(100).await;
    let now = desk.read(&row).await;
    assert_eq!(now.state, SeriesState::Stopped);
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0], "nothing more");
    let left: u32 = now.people.left.values().sum();
    let people = now.people;
    assert_eq!((people.inside, people.finished, left), (0, 0, PEOPLE));
}

/// A module that finds a reason to stand still says which one, and nobody goes on.
pub async fn pausing_by_itself(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    desk.runs(&row, three_mails(), GoOn::All).await;
    bench.stop_sender(&desk.workspace, desk.project).await;
    let now = desk.read(&row).await;
    let paused = now.paused.expect("why it is paused");
    assert_eq!(now.state, SeriesState::Paused);
    assert_ne!(paused.code, "by-hand");
    assert_ne!(paused.why, "");
    bench.pass(48).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0]);
}

/// When the answer of the mail service is lost, nobody knows whether the mail went. It is said as such, the person goes on after
/// a whole wait, and nothing sends it again.
pub async fn not_knowing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    desk.save(&row, vec![mail("a", 0), mail("b", 48)]).await;
    let group = desk.group().await;
    let tom = group.people[1];
    bench.waits_in_line(&desk.workspace, tom, 10).await;
    desk.runs_for(&row, &group, GoOn::All).await;
    bench.waits_in_line(&desk.workspace, tom, 0).await;
    bench.hand_over(&desk.workspace, tom).await;
    bench.pass(5).await;
    bench.lose_the_answer(&desk.workspace, tom).await;
    bench.pass(43).await;
    let now = desk.read(&row).await;
    let first = &now.mails[0];
    assert_eq!((first.sent, first.not_known, first.waiting), (2, 1, 0));
    assert_eq!((now.mails[1].sent, now.mails[1].waiting), (2, 1));
    bench.pass(5).await;
    let now = desk.read(&row).await;
    assert_eq!((now.mails[1].sent, now.mails[1].not_known), (PEOPLE, 0));
    assert_eq!(desk.mails_to(tom).await, ["text-a", "text-b"]);
}

/// Starts a series of these mails while the first one goes out to one person, waits in the line for the second for 10 hours,
/// and is with the mail service for the third.
async fn runs_with_a_line<B: Bench>(desk: &Desk<'_, B>, number: u64, mails: Vec<SeriesMail>) {
    let row = record(number);
    desk.save(&row, mails).await;
    let group: Group = desk.group().await;
    for contact in &group.people[1..] {
        let bench = desk.bench;
        bench.waits_in_line(&desk.workspace, *contact, 10).await;
    }
    desk.runs_for(&row, &group, GoOn::All).await;
    let last = group.people[2];
    desk.bench.hand_over(&desk.workspace, last).await;
    assert_eq!(desk.sent(&row).await[0], 1, "two are under way");
}

/// A pause holds the mails that are queued, a stop and a mail that is left out take them back, each in the same transaction.
/// What the mail service has can still arrive. It is said as such and never counted as taken back.
pub async fn holding_the_line(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let two_mails = || vec![mail("a", 0), mail("b", 48)];
    let paused = record(1);
    runs_with_a_line(&desk, 1, two_mails()).await;
    let first = desk.changes(&paused, Change::Pause).await;
    assert_eq!(first, Ok((SeriesState::Paused, 1, 1)));
    let again = desk.changes(&paused, Change::Pause).await;
    assert_eq!(again, Ok((SeriesState::Paused, 0, 1)), "it is held already");
    bench.pass(10).await;
    let sent = desk.sent(&paused).await;
    assert_eq!(sent, [2, 0], "what was handed over arrives");
    let runs = desk.change(&paused, Change::GoOn).await;
    assert_eq!(runs, Ok(SeriesState::Running));
    bench.pass(0).await;
    assert_eq!(desk.sent(&paused).await, [PEOPLE, 0], "each of them once");

    let stopped = record(2);
    runs_with_a_line(&desk, 2, two_mails()).await;
    let over = desk.changes(&stopped, Change::Stop).await;
    assert_eq!(over, Ok((SeriesState::Stopped, 1, 1)));
    bench.pass(10).await;
    bench.pass(48).await;
    assert_eq!(desk.sent(&stopped).await, [2, 0], "nothing more");

    let left_out = record(3);
    runs_with_a_line(&desk, 3, two_mails()).await;
    let asked = desk.leaves_out(&left_out, "a", WhyLeftOut::ByOwner);
    let answer = desk.ask_to_leave_out(asked).await;
    let answer = answer.map(|one| (one.stands, one.taken_back, one.handed_over));
    assert_eq!(answer, Ok((StepStands::LeftOut, 1, 1)));
    bench.pass(10).await;
    let now = desk.read(&left_out).await;
    let missed: u32 = now.mails[0].left_out.values().sum();
    assert_eq!((now.mails[0].sent, missed), (2, 1));
    assert_eq!(now.mails[1].waiting, PEOPLE, "and all of them go on");
}
