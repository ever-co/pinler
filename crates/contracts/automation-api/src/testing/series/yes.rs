// SPDX-License-Identifier: Apache-2.0
//! The yes to one mail of a series: what it is for, whom it is for, and when it holds no more.

use ever_pinler_approvals_api::{Covers, GoOn, People, approval_outdated};
use ever_pinler_test_utils::TEST_NOW;
use serde_json::json;
use time::Duration;

use super::{Bench, Desk, PEOPLE, asks, mail, record, step, three_mails};
use crate::{LetGo, SeriesState, SeriesWaits, StepStands, WhyLeftOut};

/// A mail that waits for its owner goes to nobody before the yes. The owner is told two days ahead, once.
pub async fn asking_the_owner(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let mails = vec![mail("a", 0), asks(mail("b", 72)), mail("c", 24)];
    let group = desk.runs(&row, mails, GoOn::All).await;
    let expected = [StepStands::Goes, StepStands::Asks, StepStands::Goes];
    assert_eq!(desk.stands(&row).await, expected);
    bench.pass(23).await;
    assert_eq!(bench.told(&desk.workspace).await, [], "too early");
    bench.pass(1).await;
    let told = bench.told(&desk.workspace).await;
    let expected = SeriesWaits {
        automation_id: desk.read(&row).await.automation,
        project_id: desk.project,
        record: row.clone(),
        step: step("b"),
        people: PEOPLE,
        to_come: 0,
        due_at: TEST_NOW + Duration::hours(72),
    };
    assert_eq!(told, [expected]);
    bench.pass(48).await;
    bench.pass(100).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0], "nobody said yes");
    assert_eq!(bench.told(&desk.workspace).await.len(), 1, "told once");
    assert_eq!(desk.let_go(&row, "b", &group).await, Ok(StepStands::Goes));
    bench.pass(0).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, PEOPLE, 0]);
    let late = desk.leave_out(&row, "b").await;
    assert_eq!(late, Ok(StepStands::Goes), "everybody has it");
    let never_asked = desk.let_go(&row, "c", &group).await;
    assert_eq!(never_asked, Ok(StepStands::Goes));
    bench.pass(24).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE; 3]);
}

/// A yes to a mail names this mail as it is now, its words, its sender and the people the series started with. Any other yes
/// lets nothing go.
pub async fn reading_the_yes(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let mails = vec![mail("a", 0), asks(mail("b", 48)), asks(mail("c", 24))];
    let group = desk.runs(&row, mails, GoOn::All).await;
    let others = desk.group().await;
    let right = desk.lets_go(&row, "b", &group).await;
    let with = |change: &dyn Fn(&mut Covers)| {
        let mut covers = right.approval.covers().clone();
        change(&mut covers);
        LetGo {
            approval: desk.yes_to(covers),
            ..right.clone()
        }
    };
    let to_another = desk.lets_go(&row, "c", &group).await.approval;
    let whole = desk.yes(&row, &group, GoOn::All).await;
    let other = bench.mark(&json!("something"));
    let for_others = |covers: &mut Covers| {
        covers.people = Some(People::Snapshot {
            snapshot: others.snapshot.0,
            count: PEOPLE,
        });
    };
    let of = |approval| LetGo {
        approval,
        ..right.clone()
    };
    let wrong = [
        (with(&|covers| covers.plan = None), "no mail in it"),
        (
            with(&|covers| covers.texts = vec![other.clone()]),
            "other words",
        ),
        (
            with(&|covers| covers.sender = Some(other.clone())),
            "another sender",
        ),
        (with(&for_others), "other people"),
        (with(&|covers| covers.people = None), "nobody"),
        (of(to_another), "another mail"),
        (of(whole), "the whole series"),
    ];
    for (asked, what) in wrong {
        let refused = desk.ask_to_let_go(asked).await;
        assert_eq!(refused, Err(approval_outdated()), "{what}");
    }
    bench.pass(48).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0], "no yes was for it");
    let stands = desk.ask_to_let_go(right).await;
    assert_eq!(stands, Ok(StepStands::Goes));
    bench.pass(0).await;
    bench.pass(24).await;
    let sent = desk.sent(&row).await;
    assert_eq!(sent, [PEOPLE, PEOPLE, 0], "one yes, one mail");
}

/// When somebody writes a text anew after the yes, the mail goes to nobody more. It waits for its owner again, who is told,
/// whether it had a yes of its own or the one to the whole series.
pub async fn changing_a_text(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let mails = vec![mail("a", 0), mail("b", 72), asks(mail("c", 72))];
    let group = desk.runs(&row, mails, GoOn::All).await;
    bench.rewrite(&desk.workspace, "text-a").await;
    bench.rewrite(&desk.workspace, "text-b").await;
    let expected = [StepStands::Goes, StepStands::Asks, StepStands::Asks];
    assert_eq!(desk.stands(&row).await, expected, "the first one is out");
    bench.pass(72).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0], "nobody read this");
    assert_eq!(desk.let_go(&row, "b", &group).await, Ok(StepStands::Goes));
    bench.pass(0).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, PEOPLE, 0]);

    let old = desk.lets_go(&row, "c", &group).await;
    let stands = desk.ask_to_let_go(old.clone()).await;
    assert_eq!(stands, Ok(StepStands::Goes));
    bench.pass(24).await;
    bench.rewrite(&desk.workspace, "text-c").await;
    assert_eq!(desk.stands(&row).await[2], StepStands::Asks);
    let refused = desk.ask_to_let_go(old).await;
    assert_eq!(refused, Err(approval_outdated()), "a yes to the old words");
    bench.pass(48).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, PEOPLE, 0]);
    assert_eq!(desk.let_go(&row, "c", &group).await, Ok(StepStands::Goes));
    bench.pass(0).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE; 3]);
    let told = bench.told(&desk.workspace).await;
    let steps: Vec<&str> = told.iter().map(|one| one.step.as_str()).collect();
    assert_eq!(steps, ["b", "c"], "the owner hears of each");
}

/// The same words, but another audience or another sender: whoever said yes read who gets it and who it comes from. So the mail
/// waits for its owner again, and no yes from before lets it go.
pub async fn changing_who_gets_it(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let mails = vec![mail("a", 0), mail("b", 48), asks(mail("c", 48))];
    let group = desk.runs(&row, mails, GoOn::All).await;
    bench.move_audience(&desk.workspace, "text-b").await;
    let expected = [StepStands::Goes, StepStands::Asks, StepStands::Asks];
    assert_eq!(desk.stands(&row).await, expected, "others would get it");
    bench.pass(48).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0]);
    assert_eq!(desk.let_go(&row, "b", &group).await, Ok(StepStands::Goes));
    bench.pass(0).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, PEOPLE, 0]);

    let old = desk.lets_go(&row, "c", &group).await;
    let stands = desk.ask_to_let_go(old.clone()).await;
    assert_eq!(stands, Ok(StepStands::Goes));
    bench.change_sender(&desk.workspace, desk.project).await;
    assert_eq!(desk.stands(&row).await[2], StepStands::Asks);
    let refused = desk.ask_to_let_go(old).await;
    assert_eq!(refused, Err(approval_outdated()), "from the old sender");
    bench.pass(48).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, PEOPLE, 0]);
    assert_eq!(desk.let_go(&row, "c", &group).await, Ok(StepStands::Goes));
    bench.pass(0).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE; 3]);
}

/// A mail whose words change and change back waits each time, and its owner is told each time. A yes holds for its words, also
/// when they were others in between.
pub async fn changing_back(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let mails = vec![mail("a", 0), asks(mail("b", 72))];
    let group = desk.runs(&row, mails, GoOn::All).await;
    bench.pass(24).await;
    bench.rewrite(&desk.workspace, "text-b").await;
    bench.pass(1).await;
    bench.write_back(&desk.workspace, "text-b").await;
    bench.pass(1).await;
    let told = bench.told(&desk.workspace).await;
    let steps: Vec<&str> = told.iter().map(|one| one.step.as_str()).collect();
    assert_eq!(
        steps,
        ["b", "b", "b"],
        "it waits with other words each time"
    );
    assert_eq!(desk.let_go(&row, "b", &group).await, Ok(StepStands::Goes));
    bench.rewrite(&desk.workspace, "text-b").await;
    assert_eq!(desk.stands(&row).await[1], StepStands::Asks);
    bench.write_back(&desk.workspace, "text-b").await;
    let stands = desk.stands(&row).await[1];
    assert_eq!(stands, StepStands::Goes, "the yes was for these words");
    bench.pass(46).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE; 2]);
}

/// Whoever left does not keep a mail open. When everybody who is still inside has it, there is nothing to leave out.
pub async fn leaving_out_late(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let group = desk.runs(&row, three_mails(), GoOn::All).await;
    let (workspace, project) = (&desk.workspace, desk.project);
    bench.answers(workspace, project, group.people[2]).await;
    bench.pass(48).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, PEOPLE - 1, 0]);
    let late = desk.leave_out(&row, "b").await;
    assert_eq!(late, Ok(StepStands::Goes), "nobody can still come to it");
    let in_time = desk.leave_out(&row, "c").await;
    assert_eq!(in_time, Ok(StepStands::LeftOut));
    let expected = [StepStands::Goes, StepStands::Goes, StepStands::LeftOut];
    assert_eq!(desk.stands(&row).await, expected);
}

/// The owner can answer before being asked. Every mail can be left out until it goes, and that stops nobody.
pub async fn leaving_out(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let mails = vec![mail("a", 0), asks(mail("b", 72)), mail("c", 24)];
    let group = desk.runs(&row, mails.clone(), GoOn::All).await;
    let asked = desk.leaves_out(&row, "b", WhyLeftOut::DayIsOver);
    let left_out = desk.ask_to_leave_out(asked).await;
    let stands = left_out.map(|one| one.stands);
    assert_eq!(stands, Ok(StepStands::LeftOut));
    let late = desk.let_go(&row, "b", &group).await;
    assert_eq!(late, Ok(StepStands::LeftOut), "it stays left out");
    bench.pass(72).await;
    let now = desk.read(&row).await;
    let reason = now.mails[1].left_out_for.map(|one| (one.reason, one.at));
    assert_eq!(reason, Some((WhyLeftOut::DayIsOver, TEST_NOW)));
    let left_out = now.mails[1].left_out.get(WhyLeftOut::DayIsOver.code());
    assert_eq!((left_out, now.mails[1].sent), (Some(&PEOPLE), 0));
    assert_eq!((now.people.inside, now.mails[2].waiting), (PEOPLE, PEOPLE));
    bench.pass(24).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, PEOPLE]);

    let early = record(2);
    let group = desk.runs(&early, mails.clone(), GoOn::All).await;
    let stands = desk.let_go(&early, "b", &group).await;
    assert_eq!(stands, Ok(StepStands::Goes));
    bench.pass(71).await;
    assert_eq!(desk.sent(&early).await, [PEOPLE, 0, 0], "a yes is no hurry");
    bench.pass(1).await;
    assert_eq!(desk.sent(&early).await, [PEOPLE, PEOPLE, 0]);
    assert_eq!(bench.told(&desk.workspace).await, [], "nothing to ask");

    let changes = record(3);
    let group = desk.runs(&changes, mails, GoOn::All).await;
    let stands = desk.let_go(&changes, "b", &group).await;
    assert_eq!(stands, Ok(StepStands::Goes));
    for id in ["b", "c"] {
        let left_out = desk.leave_out(&changes, id).await;
        assert_eq!(left_out, Ok(StepStands::LeftOut), "{id} did not go yet");
    }
    bench.pass(72).await;
    bench.pass(24).await;
    let now = desk.read(&changes).await;
    let sent: Vec<u32> = now.mails.iter().map(|mail| mail.sent).collect();
    assert_eq!(
        (now.state, sent),
        (SeriesState::Finished, vec![PEOPLE, 0, 0])
    );
}

/// A yes that asks before each mail makes every later one wait, whatever was saved.
pub async fn asking_each(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let group = desk.runs(&row, three_mails(), GoOn::AskEach).await;
    let expected = [StepStands::Goes, StepStands::Asks, StepStands::Asks];
    assert_eq!(desk.stands(&row).await, expected);
    bench.pass(48).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0]);
    assert_eq!(desk.let_go(&row, "b", &group).await, Ok(StepStands::Goes));
    bench.pass(0).await;
    bench.pass(24).await;
    let sent = desk.sent(&row).await;
    assert_eq!(sent, [PEOPLE, PEOPLE, 0], "one yes, one mail");
    let told = bench.told(&desk.workspace).await;
    let steps: Vec<&str> = told.iter().map(|one| one.step.as_str()).collect();
    assert_eq!(steps, ["b", "c"]);
}
