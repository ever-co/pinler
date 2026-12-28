// SPDX-License-Identifier: Apache-2.0
//! What happens to the others, and who hears of it, when somebody leaves.

use std::future::poll_fn;
use std::pin::pin;
use std::task::Poll;

use ever_pinler_core::id::ContactId;
use ever_pinler_subscribers_api::AudienceId;
use uuid::Uuid;

use super::{Bench, Desk, ONCE};
use crate::testing::{MadeUp, MailStands, Told};
use crate::{AutomationId, EnrolmentId, Leave, LeaveFrom, LeaveReason, Left, MERGED, Stands};

const NEWS: AudienceId = AudienceId(Uuid::from_u128(0xB0_0001));
const OFFERS: AudienceId = AudienceId(Uuid::from_u128(0xB0_0002));

/// Whoever leaves one audience leaves what writes to it, and nothing else. Whoever wants no more mail leaves everything.
pub async fn leaving_an_audience(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let writes_to = |writes_to| MadeUp { writes_to, ..ONCE };
    let news = desk.automation(writes_to(Some(NEWS))).await;
    let offers = desk.automation(writes_to(Some(OFFERS))).await;
    let tasks = desk.automation(writes_to(None)).await;
    let (ines, tom) = (desk.person().await, desk.person().await);
    for (count, automation) in [news, offers, tasks].into_iter().enumerate() {
        let key = |who: &str| format!("import:{who}:{count}");
        desk.comes_in(&key("ines"), automation, ines).await;
        desk.comes_in(&key("tom"), automation, tom).await;
    }
    let unsubscribes = async |from| {
        let asked = Leave {
            reason: LeaveReason::Unsubscribed,
            ..desk.goes(ines, from)
        };
        desk.leaves(asked).await.expect("she may go").ended
    };
    let elsewhere = LeaveFrom::Audience(AudienceId(Uuid::nil()));
    assert_eq!(unsubscribes(elsewhere).await, 0, "nothing writes to it");
    assert_eq!(unsubscribes(LeaveFrom::Audience(NEWS)).await, 1);
    for (count, still) in [offers, tasks].into_iter().enumerate() {
        let stands = desk.enrol(&format!("again:{count}"), still, ines).await;
        let is_inside = matches!(stands, Stands::InsideAlready(_));
        assert!(is_inside, "the others go on, and she stands {stands:?}");
    }
    assert_eq!(
        unsubscribes(LeaveFrom::Audience(NEWS)).await,
        0,
        "once is all"
    );
    assert_eq!(unsubscribes(LeaveFrom::Everything).await, 2, "no more mail");
    assert_eq!(
        desk.leave(tom, LeaveFrom::Everything).await,
        Ok(3),
        "Tom was still inside"
    );
}

/// A mail that waits is taken back in the transaction of the caller. One that the mail service has is said as such.
pub async fn taking_mails_back(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (welcome, news) = (desk.automation(ONCE).await, desk.automation(ONCE).await);
    let (ines, tom) = (desk.person().await, desk.person().await);
    let stay = desk.comes_in("import:1", welcome, ines).await;
    let other_stay = desk.comes_in("import:2", news, ines).await;
    let of_tom = desk.comes_in("import:3", welcome, tom).await;
    let mails = [
        (stay, MailStands::Waits),
        (stay, MailStands::Waits),
        (stay, MailStands::HandedOver),
        (other_stay, MailStands::Waits),
        (of_tom, MailStands::Waits),
    ];
    let acme = &desk.workspace;
    for (stay, stands) in mails {
        bench.add_mail(acme, stay, stands).await;
    }
    assert_eq!(bench.waiting_mails(acme, ines).await, 3);
    let leaves = || desk.goes(ines, LeaveFrom::Automation(welcome));
    let expected = Left {
        ended: 1,
        taken_back: 2,
        handed_over: 1,
    };
    let transaction = bench.begin(acme.id).await;
    let left = desk.service.leave(&desk.call, &transaction, leaves()).await;
    assert_eq!(left, Ok(Ok(expected)));
    bench.undo(transaction).await;
    assert_eq!(bench.waiting_mails(acme, ines).await, 3, "she stays");

    assert_eq!(desk.leaves(leaves()).await, Ok(expected));
    assert_eq!(bench.waiting_mails(acme, ines).await, 1, "of the other one");
    assert_eq!(
        desk.leaves(leaves()).await,
        Ok(Left::default()),
        "once is all"
    );
    assert_eq!(bench.waiting_mails(acme, tom).await, 1, "Tom gets his");
}

impl<B: Bench> Desk<'_, B> {
    /// Ends this stay for this reason, or lets it reach the end without one.
    async fn is_over(
        &self,
        stay: EnrolmentId,
        contact: ContactId,
        automation: AutomationId,
        reason: Option<LeaveReason>,
    ) {
        let Some(reason) = reason else {
            return self.bench.finish(&self.workspace, stay).await;
        };
        let asked = Leave {
            reason,
            ..self.goes(contact, LeaveFrom::Automation(automation))
        };
        let left = self.leaves(asked).await;
        assert_eq!(left.map(|left| left.ended), Ok(1));
    }
}

/// What the others were told of a stay: whose it is, where, and the code when it ended.
type Heard = (EnrolmentId, AutomationId, ContactId, Option<String>);

async fn heard<B: Bench>(desk: &Desk<'_, B>) -> Vec<Heard> {
    let told = desk.bench.told(&desk.workspace).await.into_iter();
    let heard = told.map(|told| match told {
        Told::Started(one) => {
            assert_eq!(one.project_id, desk.project);
            (one.enrolment_id, one.automation_id, one.contact_id, None)
        }
        Told::Left(one) => {
            assert_eq!(one.project_id, desk.project);
            let code = Some(one.code);
            (one.enrolment_id, one.automation_id, one.contact_id, code)
        }
    });
    heard.collect()
}

/// The others hear once who came in and once who left, with the reason. Of what is undone they hear nothing.
pub async fn telling(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let small = MadeUp { places: 8, ..ONCE };
    let welcome = desk.automation(small).await;
    let mut expected: Vec<Heard> = Vec::new();
    for reason in LeaveReason::ALL {
        let code = reason.code();
        let person = desk.person().await;
        let transaction = bench.begin(desk.workspace.id).await;
        let asked = desk.wants(&format!("undone:{code}"), welcome, person);
        let stands = desk.service.enrol(&desk.call, &transaction, asked).await;
        assert!(matches!(stands, Ok(Ok(Stands::In(_)))), "{stands:?}");
        bench.undo(transaction).await;
        assert_eq!(heard(&desk).await, expected, "nobody came in");

        let stay = desk.comes_in(code, welcome, person).await;
        for key in [code.to_owned(), format!("again:{code}")] {
            desk.enrol(&key, welcome, person).await;
        }
        expected.push((stay, welcome, person, None));
        assert_eq!(heard(&desk).await, expected, "came in once");

        let leaves = || Leave {
            reason,
            ..desk.goes(person, LeaveFrom::Automation(welcome))
        };
        let transaction = bench.begin(desk.workspace.id).await;
        let left = desk.service.leave(&desk.call, &transaction, leaves()).await;
        assert_eq!(left.map(|left| left.map(|left| left.ended)), Ok(Ok(1)));
        bench.undo(transaction).await;
        assert_eq!(heard(&desk).await, expected, "nobody left");

        for ended in [1, 0] {
            let left = desk.leaves(leaves()).await;
            assert_eq!(left.map(|left| left.ended), Ok(ended));
        }
        expected.push((stay, welcome, person, Some(code.to_owned())));
        assert_eq!(heard(&desk).await, expected, "left once, and why");
    }
    let late = desk.person().await;
    let stands = desk.enrol("late", welcome, late).await;
    let Stands::InLine(stay) = stands else {
        unreachable!("every place is taken, and they stand {stands:?}");
    };
    assert_eq!(heard(&desk).await, expected, "in line is not inside");
    let from = LeaveFrom::Automation(welcome);
    assert_eq!(desk.leave(late, from).await, Ok(1));
    let code = LeaveReason::ByHand.code().to_owned();
    expected.push((stay, welcome, late, Some(code)));
    assert_eq!(heard(&desk).await, expected, "out of the line");
}

/// Two ids of one person are one stay and one mail, whichever of them somebody asks with.
pub async fn merging(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let acme = &desk.workspace;
    let welcome = desk.automation(ONCE).await;
    let (ines, at_work) = (desk.person().await, desk.person().await);
    let stay = desk.comes_in("import:1", welcome, at_work).await;
    bench.merge(acme, desk.project, at_work, ines).await;
    for (key, id) in [("import:2", ines), ("import:3", at_work)] {
        let stands = desk.enrol(key, welcome, id).await;
        assert_eq!(stands, Stands::InsideAlready(stay), "{key} is her too");
    }
    let same_key = desk.enrol("import:1", welcome, ines).await;
    assert_eq!(same_key, Stands::In(stay), "the same key once more");
    let from = LeaveFrom::Automation(welcome);
    assert_eq!(desk.leave(at_work, from).await, Ok(1), "by her old id");
    for (key, id) in [("import:4", ines), ("import:5", at_work)] {
        let stands = desk.enrol(key, welcome, id).await;
        let was_in_it = matches!(stands, Stands::NotIn { .. });
        assert!(was_in_it, "{key} was in it, and stands {stands:?}");
    }

    let (tom, at_home) = (desk.person().await, desk.person().await);
    let first = desk.comes_in("import:6", welcome, at_home).await;
    let second = desk.comes_in("import:7", welcome, tom).await;
    for stay in [first, second] {
        bench.add_mail(acme, stay, MailStands::Waits).await;
    }
    bench.merge(acme, desk.project, at_home, tom).await;
    assert_eq!(bench.waiting_mails(acme, tom).await, 1, "one mail");
    let heard = heard(&desk).await;
    let merged = heard
        .iter()
        .filter(|(.., code)| code.as_deref() == Some(MERGED));
    let merged: Vec<EnrolmentId> = merged.map(|(stay, ..)| *stay).collect();
    assert_eq!(merged, [second], "the longer stay goes on");
    let stands = desk.enrol("import:8", welcome, tom).await;
    assert_eq!(stands, Stands::InsideAlready(first));
    assert_eq!(
        desk.leave(tom, LeaveFrom::Everything).await,
        Ok(1),
        "one stay"
    );
}

/// Whoever is through, answered, wants no more mail, complained or reached the goal by one id is out by every id, whichever of
/// them stays. What is about one id alone, such as an address that takes no mail, ends nothing for the other one.
pub async fn merging_who_left(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let welcome = desk.automation(ONCE).await;
    // Whoever was erased has no id to merge.
    let reasons = LeaveReason::ALL
        .into_iter()
        .filter(|reason| *reason != LeaveReason::Erased);
    let ends: Vec<Option<LeaveReason>> = reasons.map(Some).chain([None]).collect();
    for (number, reason) in (1..).zip(ends.repeat(2)) {
        let (one, other) = (desk.person().await, desk.person().await);
        let first = desk.comes_in(&format!("one:{number}"), welcome, one).await;
        let second = desk
            .comes_in(&format!("other:{number}"), welcome, other)
            .await;
        desk.is_over(first, one, welcome, reason).await;
        let old_one_stays = number > ends.len();
        let (goes, stays) = if old_one_stays {
            (other, one)
        } else {
            (one, other)
        };
        let (acme, project) = (&desk.workspace, desk.project);
        bench.merge(acme, project, goes, stays).await;
        let is_out = reason.is_none_or(LeaveReason::counts_for_every_id);
        let stands = desk.enrol(&format!("again:{number}"), welcome, stays).await;
        match stands {
            Stands::NotIn { .. } if is_out => {}
            Stands::InsideAlready(stay) if !is_out => assert_eq!(stay, second),
            stands => unreachable!("one left for {reason:?}, and the other stands {stands:?}"),
        }
        let heard = heard(&desk).await;
        let merged = heard
            .iter()
            .filter(|(stay, .., code)| *stay == second && code.as_deref() == Some(MERGED));
        assert_eq!(merged.count(), usize::from(is_out), "{reason:?}");
    }

    let many_times = MadeUp {
        again: true,
        ..ONCE
    };
    let offers = desk.automation(many_times).await;
    for (key, was_there) in [("later", false), ("meanwhile", true)] {
        let (one, other) = (desk.person().await, desk.person().await);
        let first = desk.comes_in(&format!("one:{key}"), offers, one).await;
        let mut second = None;
        if was_there {
            second = Some(desk.comes_in(&format!("other:{key}"), offers, other).await);
        }
        let answered = Some(LeaveReason::Answered);
        desk.is_over(first, one, offers, answered).await;
        if !was_there {
            second = Some(desk.comes_in(&format!("other:{key}"), offers, other).await);
        }
        bench.merge(&desk.workspace, desk.project, one, other).await;
        let stands = desk.enrol(&format!("again:{key}"), offers, other).await;
        let is_inside = second.map(Stands::InsideAlready) == Some(stands);
        assert_eq!(is_inside, !was_there, "came in {key}");
    }
}

/// A mail that the mail service has cannot be called back. So the stay it belongs to goes on, and nothing of the other one goes
/// out as well.
pub async fn merging_what_is_sent(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let acme = &desk.workspace;
    let welcome = desk.automation(ONCE).await;
    let (tom, at_home) = (desk.person().await, desk.person().await);
    let first = desk.comes_in("import:1", welcome, tom).await;
    let second = desk.comes_in("import:2", welcome, at_home).await;
    let mails = [(first, MailStands::Waits), (second, MailStands::HandedOver)];
    for (stay, stands) in mails {
        bench.add_mail(acme, stay, stands).await;
    }
    bench.merge(acme, desk.project, at_home, tom).await;
    assert_eq!(bench.waiting_mails(acme, tom).await, 0, "one mail");
    let stands = desk.enrol("import:3", welcome, tom).await;
    assert_eq!(stands, Stands::InsideAlready(second));
    let left = desk.leaves(desk.goes(tom, LeaveFrom::Everything)).await;
    let expected = Left {
        ended: 1,
        taken_back: 0,
        handed_over: 1,
    };
    assert_eq!(left, Ok(expected));
}

/// Two requests at once let one person in once, and take them out once. A race does not come every time, so it is tried with
/// several people.
pub async fn two_at_once(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let welcome = desk.automation(ONCE).await;
    for number in 0..5 {
        let person = desk.person().await;
        let [first, second] = ["import", "form"].map(|who| format!("{who}:{number}"));
        let first = desk.enrol(&first, welcome, person);
        let second = desk.enrol(&second, welcome, person);
        let stay = match side_by_side(first, second).await {
            (Stands::In(stay), Stands::InsideAlready(same))
            | (Stands::InsideAlready(same), Stands::In(stay))
                if stay == same =>
            {
                stay
            }
            both => unreachable!("they came in once, and stand {both:?}"),
        };
        let leaves = || desk.leave(person, LeaveFrom::Everything);
        let left = side_by_side(leaves(), leaves()).await;
        assert!(matches!(left, (Ok(1), Ok(0)) | (Ok(0), Ok(1))), "{left:?}");
        let of_them = |told: &Heard| told.0 == stay;
        let told = heard(&desk).await;
        assert_eq!(told.iter().filter(|one| of_them(one)).count(), 2);
        assert_eq!(told.len(), 2 * (number + 1), "one came in, and left");
    }
}

/// Runs both, each as far as it gets while the other one waits.
async fn side_by_side<A, B>(
    first: impl Future<Output = A>,
    second: impl Future<Output = B>,
) -> (A, B) {
    let (mut first, mut second) = (pin!(first), pin!(second));
    let (mut one, mut other) = (None, None);
    poll_fn(|context| {
        if one.is_none()
            && let Poll::Ready(done) = first.as_mut().poll(context)
        {
            one = Some(done);
        }
        if other.is_none()
            && let Poll::Ready(done) = second.as_mut().poll(context)
        {
            other = Some(done);
        }
        if one.is_none() || other.is_none() {
            return Poll::Pending;
        }
        one.take()
            .zip(other.take())
            .map_or(Poll::Pending, Poll::Ready)
    })
    .await
}
