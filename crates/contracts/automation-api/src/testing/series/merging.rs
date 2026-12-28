// SPDX-License-Identifier: Apache-2.0
//! Two people who turn out to be one, while one of them is further than the other, or out.

use ever_pinler_approvals_api::GoOn;
use ever_pinler_core::id::ContactId;

use super::{Bench, Desk, PEOPLE, mail, record, three_mails};
use crate::{LeaveReason, MERGED, SeriesMail, SeriesState, SeriesWait};

/// Whoever got every mail by one id gets none again by the other.
pub async fn merging_who_is_through(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    desk.save(&row, three_mails()).await;
    let group = desk.group().await;
    let [ines, tom, _]: [ContactId; 3] = group.people.clone().try_into().expect("three people");
    let (workspace, project) = (&desk.workspace, desk.project);
    bench.waits_in_line(workspace, ines, 30).await;
    desk.runs_for(&row, &group, GoOn::All).await;
    bench.waits_in_line(workspace, ines, 0).await;
    for hours in [30, 18, 24] {
        bench.pass(hours).await;
    }
    assert_eq!(
        desk.sent(&row).await,
        [PEOPLE, 2, 2],
        "Ines is at the second"
    );
    bench.merge(workspace, project, tom, ines).await;
    bench.pass(6).await;
    bench.pass(24).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 2, 2], "she has them all");
    let now = desk.read(&row).await;
    assert_eq!((now.people.inside, now.people.finished), (0, 2));
    assert_eq!(now.people.left.get(MERGED), Some(&1), "{:?}", now.people);
    assert_eq!(now.state, SeriesState::Finished);
}

/// Whoever answered by one id gets nothing more by the other, whichever id stays. An address that takes no mail says nothing
/// about the other address.
pub async fn merging_who_left(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (workspace, project) = (&desk.workspace, desk.project);
    let mails = || vec![mail("a", 0), mail("b", 48)];
    for number in 1..=4 {
        let row = record(number);
        let group = desk.runs(&row, mails(), GoOn::All).await;
        let (left, inside) = (group.people[0], group.people[1]);
        let answered = number <= 2;
        let reason = if answered {
            bench.answers(workspace, project, left).await;
            LeaveReason::Answered
        } else {
            bench.bounces(workspace, project, left).await;
            LeaveReason::Bounced
        };
        if number % 2 == 0 {
            bench.merge(workspace, project, left, inside).await;
        } else {
            bench.merge(workspace, project, inside, left).await;
        }
        bench.pass(48).await;
        let second = if answered { 1 } else { 2 };
        let sent = desk.sent(&row).await;
        assert_eq!(sent, [PEOPLE, second], "one id {}", reason.code());
        let people = desk.read(&row).await.people;
        assert_eq!(people.left.get(reason.code()), Some(&1), "{people:?}");
        let merged = answered.then_some(&1);
        assert_eq!(people.left.get(MERGED), merged, "{people:?}");
    }
}

/// A mail that the mail service has cannot be called back, so its stay goes on, and what is queued for the other id does not go
/// out as well. The person gets nothing again that either id got.
pub async fn merging_what_is_sent(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (workspace, project) = (&desk.workspace, desk.project);
    let row = record(1);
    let group = desk.runs(&row, three_mails(), GoOn::All).await;
    let [ines, tom, _]: [ContactId; 3] = group.people.try_into().expect("three people");
    for contact in [ines, tom] {
        bench.waits_in_line(workspace, contact, 5).await;
    }
    bench.pass(48).await;
    bench.hand_over(workspace, tom).await;
    bench.merge(workspace, project, tom, ines).await;
    for contact in [ines, tom] {
        bench.waits_in_line(workspace, contact, 0).await;
    }
    bench.pass(5).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 2, 0], "one of the two");
    bench.pass(24).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 2, 2]);

    let row = record(2);
    let mut mails = three_mails();
    mails.push(mail("d", 24));
    let group = desk.runs(&row, mails, GoOn::All).await;
    let [ines, tom, _]: [ContactId; 3] = group.people.try_into().expect("three people");
    bench.waits_in_line(workspace, tom, 60).await;
    bench.pass(48).await;
    bench.hand_over(workspace, tom).await;
    bench.waits_in_line(workspace, tom, 0).await;
    bench.pass(24).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 2, 2, 0], "Tom is behind");
    bench.merge(workspace, project, tom, ines).await;
    bench.pass(24).await;
    let sent = desk.sent(&row).await;
    assert_eq!(sent, [PEOPLE, 2, 2, 1], "a mail to her is under way");
    bench.pass(12).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, PEOPLE, 2, 1]);
    bench.pass(24).await;
    let sent = desk.sent(&row).await;
    assert_eq!(sent, [PEOPLE, PEOPLE, 2, 2], "she has the third already");
    assert_eq!(desk.read(&row).await.state, SeriesState::Finished);
}

/// Twenty hours lie between two mails to one person, also when they came to two ids.
pub async fn merging_too_soon(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (workspace, project) = (&desk.workspace, desk.project);
    let row = record(1);
    let second = SeriesMail {
        wait: Some(SeriesWait::Hours(30)),
        ..mail("b", 0)
    };
    desk.save(&row, vec![mail("a", 0), second]).await;
    let group = desk.group().await;
    let [ines, tom, _]: [ContactId; 3] = group.people.clone().try_into().expect("three people");
    bench.waits_in_line(workspace, tom, 25).await;
    desk.runs_for(&row, &group, GoOn::All).await;
    bench.waits_in_line(workspace, tom, 0).await;
    bench.pass(25).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0]);
    bench.merge(workspace, project, tom, ines).await;
    bench.pass(5).await;
    bench.pass(14).await;
    let sent = desk.sent(&row).await;
    assert_eq!(sent, [PEOPLE, 1], "19 hours after the later one");
    bench.pass(11).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 2]);
}
