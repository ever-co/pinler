// SPDX-License-Identifier: Apache-2.0
//! People who stand at different places, who are one person, or who left.

use ever_pinler_approvals_api::GoOn;
use ever_pinler_core::id::ContactId;
use ever_pinler_test_utils::TEST_NOW;
use time::Duration;

use super::{Bench, Desk, PEOPLE, asks, group_of, mail, record, step, three_mails};
use crate::{MERGED, PersonStands, SeriesPerson, SeriesState, StepStands, WhyLeftOut};

/// A mail can leave later for one person than for the others, and then they stand at different places. One yes to a mail
/// holds for those who come to it later too, and so does leaving it out. The owner is told how many they are.
pub async fn at_different_places(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let mails = vec![
        mail("a", 0),
        asks(mail("b", 48)),
        mail("c", 24),
        mail("d", 24),
    ];
    desk.save(&row, mails).await;
    let group = desk.group().await;
    let late = group.people[2];
    bench.waits_in_line(&desk.workspace, late, 30).await;
    desk.runs_for(&row, &group, GoOn::All).await;
    bench.waits_in_line(&desk.workspace, late, 0).await;
    let now = desk.read(&row).await;
    let mails = &now.mails;
    assert_eq!((mails[0].sent, mails[0].waiting), (2, 1));
    assert_eq!((mails[1].waiting, mails[1].to_come), (2, 1));
    bench.pass(1).await;
    let told = bench.told(&desk.workspace).await;
    let told: Vec<(u32, u32)> = told.iter().map(|one| (one.people, one.to_come)).collect();
    assert_eq!(told, [(2, 1)], "two wait, and one can still come");
    assert_eq!(desk.let_go(&row, "b", &group).await, Ok(StepStands::Goes));
    bench.pass(29).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0, 0]);
    bench.pass(18).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 2, 0, 0]);

    let asked = desk.leaves_out(&row, "c", WhyLeftOut::EndIsOver);
    let left_out = desk.ask_to_leave_out(asked).await;
    let stands = left_out.map(|one| one.stands);
    assert_eq!(stands, Ok(StepStands::LeftOut));
    bench.pass(30).await;
    let sent = desk.sent(&row).await;
    assert_eq!(sent, [PEOPLE, PEOPLE, 0, 0], "the yes was for them too");
    let left_out = |now: &crate::SeriesNow| now.mails[2].left_out.values().sum::<u32>();
    assert_eq!(left_out(&desk.read(&row).await), 2);
    bench.pass(24).await;
    let now = desk.read(&row).await;
    assert_eq!((left_out(&now), now.mails[2].sent), (PEOPLE, 0));
    bench.pass(24).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, PEOPLE, 0, PEOPLE]);
    assert_eq!(desk.read(&row).await.state, SeriesState::Finished);
    assert_eq!(bench.told(&desk.workspace).await.len(), 1);
}

/// Somebody with two ids comes in once. Two people who turn out to be one get each later mail once, under the id that stays.
pub async fn one_person_twice(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    desk.save(&row, three_mails()).await;
    let group = desk.group().await;
    let [ines, tom, eva]: [ContactId; 3] = group.people.clone().try_into().expect("three people");
    let (workspace, project) = (&desk.workspace, desk.project);
    bench.merge(workspace, project, tom, ines).await;
    desk.runs_for(&row, &group, GoOn::All).await;
    let people = desk.read(&row).await.people;
    assert_eq!((people.came_in, people.inside), (2, 2));
    assert_eq!(people.not_in.get(MERGED), Some(&1), "{people:?}");
    assert_eq!(desk.sent(&row).await, [2, 0, 0]);
    assert_eq!(desk.mails_to(ines).await, ["text-a"]);
    assert_eq!(desk.mails_to(tom).await, [] as [&str; 0]);
    let stands = desk.people(&row).await;
    let second = stands.iter().find(|one| one.contact == tom);
    let not_in = PersonStands::NotIn {
        code: MERGED.to_owned(),
    };
    assert_eq!(second.map(|one| &one.stands), Some(&not_in));

    bench.merge(workspace, project, eva, ines).await;
    bench.pass(48).await;
    assert_eq!(desk.mails_to(ines).await, ["text-a", "text-b"]);
    assert_eq!(desk.mails_to(eva).await, ["text-a"], "before the merge");
    let people = desk.read(&row).await.people;
    assert_eq!((people.came_in, people.inside), (2, 1));
    assert_eq!(people.left.get(MERGED), Some(&1), "{people:?}");
}

/// Each person of the snapshot stands somewhere, page by page. Whoever answered left, and gets nothing more.
pub async fn who_stands_where(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    desk.save(&row, vec![mail("a", 0), mail("b", 48)]).await;
    let group = desk.group().await;
    assert_eq!(desk.people(&row).await, [], "nobody before the start");
    let [ines, tom, eva]: [ContactId; 3] = group.people.clone().try_into().expect("three people");
    bench.waits_in_line(&desk.workspace, tom, 5).await;
    desk.runs_for(&row, &group, GoOn::All).await;
    bench.answers(&desk.workspace, desk.project, eva).await;
    let first = desk.ask_for_people(&row, None, 2).await;
    let first = first.expect("an answer").expect("a series");
    let expected = [
        SeriesPerson {
            contact: ines,
            stands: PersonStands::WaitsFor {
                step: step("b"),
                at: TEST_NOW + Duration::hours(48),
            },
        },
        SeriesPerson {
            contact: tom,
            stands: PersonStands::OnItsWay { step: step("a") },
        },
    ];
    assert_eq!(first, expected);
    let rest = desk.ask_for_people(&row, Some(tom), 2).await;
    let rest = rest.expect("an answer").expect("a series");
    let answered = PersonStands::Left {
        code: "answered".to_owned(),
        at: TEST_NOW,
    };
    let expected = [SeriesPerson {
        contact: eva,
        stands: answered,
    }];
    assert_eq!(rest, expected);
    let people = desk.read(&row).await.people;
    assert_eq!((people.came_in, people.inside), (PEOPLE, 2));
    assert_eq!(people.left.get("answered"), Some(&1), "{people:?}");

    bench.waits_in_line(&desk.workspace, tom, 0).await;
    bench.pass(5).await;
    bench.pass(48).await;
    assert_eq!(desk.mails_to(eva).await, ["text-a"], "nothing more");
    let at = TEST_NOW + Duration::hours(53);
    let all = desk.people(&row).await;
    let through: Vec<&PersonStands> = all[..2].iter().map(|one| &one.stands).collect();
    assert_eq!(through, [&PersonStands::Finished { at }; 2]);
}

/// The step that sends is told whose series it is for, the group of its mail, and the yes it goes out under. Everybody's first
/// mail is in one group and everybody's second in another, because an address gets one mail of a group.
pub async fn asking_the_step(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let mails = vec![mail("a", 0), asks(mail("b", 48))];
    let group = desk.runs(&row, mails, GoOn::All).await;
    let to_the_second = desk.lets_go(&row, "b", &group).await;
    let sends: Vec<_> = desk
        .read(&row)
        .await
        .mails
        .into_iter()
        .map(|mail| mail.as_it_is.map(|now| now.sends))
        .collect();
    let stands = desk.ask_to_let_go(to_the_second.clone()).await;
    assert_eq!(stands, Ok(StepStands::Goes));
    bench.pass(48).await;
    let asked = bench.asked(&desk.workspace).await;
    assert_eq!(asked.len(), 6, "two mails to three people");
    for contact in &group.people {
        let theirs = asked.iter().filter(|one| one.contact == Some(*contact));
        let theirs: Vec<_> = theirs.collect();
        let [first, second] = theirs[..] else {
            unreachable!("{contact:?} got {theirs:?}");
        };
        assert_eq!(first.what_for, second.what_for, "one stay");
        assert_ne!(first.key, second.key);
        for ((asked, id), sends) in [(first, "a"), (second, "b")].into_iter().zip(&sends) {
            assert_eq!(asked.owner.as_ref(), Some(&row));
            assert_eq!(asked.group, Some(group_of(&row, &step(id))));
            assert_eq!(&asked.sends, sends);
            assert_eq!(asked.project, desk.project);
        }
        assert_ne!(first.approval, second.approval);
        assert_eq!(second.approval.as_ref(), Some(&to_the_second.approval));
    }
    let mut stays: Vec<String> = asked.iter().map(|one| one.what_for.to_string()).collect();
    stays.sort();
    stays.dedup();
    assert_eq!(stays.len(), 3, "each has a stay of their own");
}
