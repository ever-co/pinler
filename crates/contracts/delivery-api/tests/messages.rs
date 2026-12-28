// SPDX-License-Identifier: Apache-2.0
//! What a message has to keep before it is queued, and what a call may ask.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use ever_pinler_approvals_api::{Covers, GoOn, Pace, People, PurposeKind, each_letter_asks};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{CallError, Contract, Resend};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::problem::Problem;
use ever_pinler_delivery_api::testing::{Letters, finished, test_mark, test_record};
use ever_pinler_delivery_api::{
    AfterLostAnswer, AskMay, DeliverySend, FindMessages, GroupId, MAX_MESSAGES, MAX_OLDER,
    MESSAGE_KEY, MessagesOf, NewMessage, PauseMessages, Purpose, QueueMessages, ReadMessages,
    SenderId, SentMessageId, ServiceReason, StopMessages, To, WhichMail, footer_missing,
    holds_the_group, not_approved, pace_too_high,
};
use ever_pinler_mail_api::MessageId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use ever_pinler_templates_api::FinishedMessage;
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use time::Duration;

const KINDS: [PurposeKind; 4] = [
    PurposeKind::Service,
    PurposeKind::Marketing,
    PurposeKind::Outreach,
    PurposeKind::Reply,
];

fn letters() -> Letters {
    Letters {
        project: ProjectId(CountedIds::nth(1)),
        sender: SenderId(CountedIds::nth(2)),
        sender_mark: test_mark("the sender"),
        audience: AudienceId(CountedIds::nth(3)),
        contact: ContactId(CountedIds::nth(4)),
    }
}

const fn test_to_myself() -> Purpose {
    Purpose::Service {
        reason: ServiceReason::TestToMyself,
        asked_at: None,
    }
}

fn message(kind: PurposeKind) -> NewMessage {
    letters().message(kind, "Hello Ines")
}

/// A message of this kind with a yes to this in place of its own.
fn approved_as(kind: PurposeKind, change: impl FnOnce(&mut Covers)) -> NewMessage {
    let mut message = message(kind);
    let approval = message.purpose.approval().expect("it holds a yes");
    let mut covers = approval.covers().clone();
    change(&mut covers);
    let other = letters().approval_of(covers);
    match &mut message.purpose {
        Purpose::Marketing { approval, .. }
        | Purpose::Outreach { approval, .. }
        | Purpose::Reply { approval, .. } => *approval = other,
        Purpose::Service { .. } => {}
    }
    message
}

fn mistake(message: &NewMessage) -> CallError {
    message.check().expect_err("a mistake of the caller")
}

#[test]
fn every_method_says_whether_it_is_asked_again() {
    let operations = <dyn DeliverySend as Contract>::operations();
    let marks: Vec<(&str, Resend, bool)> = operations
        .iter()
        .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
        .collect();
    let expected = [
        ("queue", Resend::Safe, true),
        ("may", Resend::Safe, false),
        ("read", Resend::Safe, false),
        ("stop", Resend::Safe, true),
        ("hold", Resend::Safe, true),
        ("release", Resend::Safe, true),
        ("find", Resend::Safe, false),
        ("note-report", Resend::Safe, true),
    ];
    assert_eq!(marks, expected);
    let name = <dyn DeliverySend as Contract>::CONTRACT.to_string();
    assert_eq!(name, "delivery.send@1");
}

#[test]
fn a_message_of_each_purpose_with_its_proof_is_fine() {
    for kind in KINDS {
        let message = message(kind);
        assert_eq!(message.check(), Ok(Ok(())), "{kind:?}");
        let sender = letters().sender_mark;
        assert_eq!(message.is_approved(&sender), Ok(()), "{kind:?}");
    }
}

#[test]
fn only_exactly_what_was_approved_goes_out() {
    for kind in [
        PurposeKind::Marketing,
        PurposeKind::Outreach,
        PurposeKind::Reply,
    ] {
        let sender = letters().sender_mark;
        let refused = Err(not_approved());
        assert_eq!(message(kind).is_approved(&test_mark("another")), refused);
        let mut changed = message(kind);
        changed.message = finished(kind, "Hello Tom");
        assert_eq!(changed.is_approved(&sender), refused);
        let mut elsewhere = message(kind);
        elsewhere.to = To::Contact(ContactId(CountedIds::nth(9)));
        assert_eq!(elsewhere.is_approved(&sender), refused);
    }
}

#[test]
fn what_does_not_fit_together_is_a_mistake_of_the_caller() {
    let with = |kind, change: fn(&mut NewMessage)| {
        let mut message = message(kind);
        change(&mut message);
        message
    };
    let mistakes = [
        with(PurposeKind::Service, |one| {
            one.to = To::WhoActs(Actor::LocalOwner);
        }),
        with(PurposeKind::Service, |one| {
            one.purpose = test_to_myself();
        }),
        with(PurposeKind::Service, |one| {
            one.purpose = test_to_myself();
            one.to = To::WhoActs(Actor::Module(ModuleId::from_static("emails")));
        }),
        with(PurposeKind::Service, |one| {
            one.message = finished(PurposeKind::Marketing, "Hello Ines");
        }),
        with(PurposeKind::Reply, |one| one.conversation = None),
        with(PurposeKind::Marketing, |one| {
            one.reminds_of = Some(SentMessageId(CountedIds::nth(5)));
        }),
        with(PurposeKind::Reply, |one| {
            let older = MessageId::new("older", "example.com").expect("a number");
            one.older = vec![older; MAX_OLDER + 1];
        }),
    ];
    for message in mistakes {
        assert_eq!(mistake(&message).code, "wrong_message", "{message:?}");
    }
    let mut test = message(PurposeKind::Service);
    test.purpose = test_to_myself();
    test.to = To::WhoActs(Actor::LocalOwner);
    assert_eq!(test.check(), Ok(Ok(())));
    test.message = finished(PurposeKind::Marketing, "Hello Ines");
    assert_eq!(
        test.check(),
        Ok(Ok(())),
        "a test shows what it is a test of"
    );
}

#[test]
fn a_proof_is_about_the_person_and_the_project_of_its_message() {
    let anybody = |covers: &mut Covers| {
        covers.people = Some(People::Snapshot {
            snapshot: CountedIds::nth(7),
            count: 2,
        });
    };
    let mut to_another = approved_as(PurposeKind::Marketing, anybody);
    assert_eq!(to_another.check(), Ok(Ok(())));
    to_another.to = To::Contact(ContactId(CountedIds::nth(9)));
    let sender = letters().sender_mark;
    assert_eq!(to_another.is_approved(&sender), Ok(()), "the yes covers it");
    assert_eq!(mistake(&to_another).code, "wrong_message");
    for kind in [
        PurposeKind::Marketing,
        PurposeKind::Outreach,
        PurposeKind::Reply,
    ] {
        let mut to_another = message(kind);
        to_another.to = To::Contact(ContactId(CountedIds::nth(9)));
        let mut elsewhere = message(kind);
        elsewhere.project = ProjectId(CountedIds::nth(8));
        for wrong in [to_another, elsewhere] {
            let found = mistake(&wrong);
            assert_eq!(found.code, "wrong_message");
            assert!(found.log.contains("a proof is about"), "{found:?}");
        }
    }
}

#[test]
fn only_a_mail_one_person_waits_for_is_sent_again() {
    let again = |kind, group| NewMessage {
        after_lost_answer: AfterLostAnswer::SendAgain,
        group,
        ..message(kind)
    };
    assert_eq!(again(PurposeKind::Service, None).check(), Ok(Ok(())));
    assert_eq!(again(PurposeKind::Marketing, None).check(), Ok(Ok(())));
    let group = Some(GroupId(CountedIds::nth(6)));
    for message in [
        again(PurposeKind::Outreach, None),
        again(PurposeKind::Reply, None),
        again(PurposeKind::Marketing, group),
    ] {
        assert_eq!(mistake(&message).code, "wrong_message");
    }
}

#[test]
fn a_key_and_the_times_have_their_limits() {
    let mut message = message(PurposeKind::Service);
    message.key = "k".repeat(MESSAGE_KEY);
    assert_eq!(message.check(), Ok(Ok(())));
    for key in [String::new(), "k".repeat(MESSAGE_KEY + 1)] {
        message.key = key;
        assert_eq!(mistake(&message).code, "wrong_key");
    }
    "emails:test:1".clone_into(&mut message.key);
    message.not_before = Some(TEST_NOW);
    message.not_after = Some(TEST_NOW);
    let refused = message.check().expect("a refusal").expect_err("no time");
    assert_eq!(refused.message, "Check the message.");
    assert_eq!(refused.errors[0].path, "not_after");
    message.not_after = Some(TEST_NOW + Duration::HOUR);
    assert_eq!(message.check(), Ok(Ok(())));
}

#[test]
fn each_letter_has_a_yes_of_its_own_within_the_ceiling() {
    let refusal = |message: &NewMessage| message.check().expect("no mistake").expect_err("refused");
    let a_day = |most| Pace {
        most_a_day: Some(most),
        ..Pace::default()
    };
    for kind in [PurposeKind::Outreach, PurposeKind::Reply] {
        let for_all = approved_as(kind, |covers| covers.go_on = GoOn::All);
        assert_eq!(refusal(&for_all), each_letter_asks());
        let for_many = approved_as(kind, |covers| {
            covers.people = Some(People::Snapshot {
                snapshot: CountedIds::nth(7),
                count: 2,
            });
        });
        assert_eq!(refusal(&for_many), each_letter_asks());
    }
    let most = approved_as(PurposeKind::Outreach, |covers| {
        covers.pace = Some(a_day(20));
    });
    assert_eq!(most.check(), Ok(Ok(())));
    let more = approved_as(PurposeKind::Outreach, |covers| {
        covers.pace = Some(a_day(21));
    });
    assert_eq!(refusal(&more), pace_too_high(20));
    let news = approved_as(PurposeKind::Marketing, |covers| {
        covers.pace = Some(a_day(21));
    });
    assert_eq!(news.check(), Ok(Ok(())));
}

#[test]
fn marketing_has_a_way_out() {
    let mut message = message(PurposeKind::Marketing);
    let mut parts = message.message.parts().clone();
    parts.text.truncate(1);
    parts.html.truncate(1);
    parts.links.clear();
    message.message = FinishedMessage::from_parts(parts).expect("a message");
    let refused: Result<(), Problem> = Err(footer_missing());
    assert_eq!(message.check(), Ok(refused));
}

#[test]
fn the_same_key_is_the_same_text_for_the_same_person() {
    let first = message(PurposeKind::Marketing);
    let newer_yes = approved_as(PurposeKind::Marketing, |covers| {
        covers.pace = Some(Pace::default());
    });
    assert!(first.says_the_same_as(&newer_yes));
    let mut other_text = first.clone();
    other_text.message = finished(PurposeKind::Marketing, "Hello Tom");
    assert!(!first.says_the_same_as(&other_text));
    let mut other_person = first.clone();
    other_person.to = To::Contact(ContactId(CountedIds::nth(9)));
    assert!(!first.says_the_same_as(&other_person));
}

#[test]
fn one_wrong_message_refuses_the_call_and_is_named() {
    let fine = message(PurposeKind::Service);
    let mut late = fine.clone();
    late.not_before = Some(TEST_NOW);
    late.not_after = Some(TEST_NOW - Duration::HOUR);
    let messages = vec![fine.clone(), late];
    let refused = QueueMessages { messages }.check().expect("no mistake");
    let refused = refused.expect_err("one of them is wrong");
    assert_eq!(refused.errors[0].path, "messages.1.not_after");
    let messages = vec![fine; MAX_MESSAGES + 1];
    let refused = QueueMessages { messages }.check().expect_err("too many");
    assert_eq!(refused.code, "too_many");
}

#[test]
fn a_call_is_at_most_8_mb_of_text() {
    let mut large = message(PurposeKind::Service);
    large.message = finished(PurposeKind::Service, &"a".repeat(100 * 1024));
    let with = |count| QueueMessages {
        messages: vec![large.clone(); count],
    };
    assert_eq!(with(40).check(), Ok(Ok(())));
    let refused = with(41)
        .check()
        .expect("no mistake")
        .expect_err("too large");
    assert_eq!(refused.errors[0].path, "messages");
}

#[test]
fn a_question_names_no_more_than_it_may() {
    let project = letters().project;
    let ask = |purpose, audience, count| {
        let contacts = vec![letters().contact; count];
        let sender = None;
        AskMay {
            project,
            contacts,
            audience,
            purpose,
            sender,
        }
        .check()
    };
    let news = Some(letters().audience);
    assert_eq!(ask(PurposeKind::Outreach, None, 500), Ok(()));
    assert_eq!(ask(PurposeKind::Marketing, news, 500), Ok(()));
    for (purpose, audience, count) in [
        (PurposeKind::Outreach, None, 501),
        (PurposeKind::Marketing, None, 1),
        (PurposeKind::Service, news, 1),
        (PurposeKind::Reply, news, 1),
    ] {
        assert!(ask(purpose, audience, count).is_err(), "{purpose:?}");
    }
    let messages = vec![SentMessageId(CountedIds::nth(5)); MAX_MESSAGES + 1];
    assert!(ReadMessages { project, messages }.check().is_err());
    let number = MessageId::new("1", "example.com").expect("a number");
    let mails = vec![WhichMail::Number(number); 201];
    assert!(FindMessages { mails }.check().is_err());
}

#[test]
fn a_stop_says_why_and_a_pause_is_never_for_a_person() {
    let project = letters().project;
    let actor = Actor::LocalOwner;
    let stop = |which: MessagesOf, why: &str| {
        let (why, actor) = (why.to_owned(), actor.clone());
        StopMessages {
            project,
            which,
            why,
            actor,
        }
        .check()
    };
    let person = MessagesOf::Contact(letters().contact);
    assert_eq!(stop(person.clone(), "They called us."), Ok(()));
    assert!(stop(person.clone(), " ").is_err());
    let records = |count| MessagesOf::Records(vec![test_record(1); count]);
    assert_eq!(stop(records(500), "Paused."), Ok(()));
    assert!(stop(records(501), "Paused.").is_err());
    let pause = |which| {
        let actor = actor.clone();
        PauseMessages {
            project,
            which,
            actor,
        }
        .check()
    };
    assert_eq!(pause(records(1)), Ok(()));
    assert!(pause(person).is_err());
}

#[test]
fn a_group_is_held_when_more_than_5_of_100_failed() {
    for (tried, failed, is_held) in [
        (19, 19, false),
        (20, 1, false),
        (20, 2, true),
        (100, 5, false),
        (100, 6, true),
    ] {
        let held = holds_the_group(tried, failed);
        assert_eq!(held, is_held, "{failed} of {tried}");
    }
}
