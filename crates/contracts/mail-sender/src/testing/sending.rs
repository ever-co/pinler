// SPDX-License-Identifier: Apache-2.0
//! Cases 3 to 19: what happens to a mail.

use ever_pinler_core::contract::{Failure, Resend};
use ever_pinler_mail_api::Header;
use ever_pinler_test_utils::TEST_NOW;

use super::bench::{Arrived, ServiceAnswer};
use super::conformance::{Run, TO, call};
use crate::failure::{MEANINGS, Meaning, codes, meaning_of};
use crate::{FindAsk, Found, LookUp, Repeats, SendKey};

/// Codes that every service has an answer for.
const EVERYWHERE: [&str; 3] = [
    codes::MESSAGE_REFUSED,
    codes::RECIPIENT_REFUSED,
    codes::LOGIN_REFUSED,
];

pub(super) async fn all(run: &Run<'_>) {
    it_takes_a_mail_for_one_person(run).await;
    the_number_and_the_way_out_arrive(run).await;
    every_script_and_both_forms_arrive(run).await;
    it_refuses_before_it_calls(run).await;
    every_stream_reaches_its_own(run).await;
    it_says_when_nobody_answers(run).await;
    every_code_has_its_kind(run).await;
    a_lost_answer_makes_no_second_mail(run).await;
    a_repeat_is_as_safe_as_it_says(run).await;
    it_finds_a_mail_as_it_says(run).await;
}

fn last(run: &Run<'_>) -> Arrived {
    let arrived = run.bench.arrived();
    arrived.last().cloned().expect("a mail that arrived")
}

/// Case 3.
async fn it_takes_a_mail_for_one_person(run: &Run<'_>) {
    let before = run.bench.arrived().len();
    run.sent(run.mail()).await;
    let arrived = run.bench.arrived();
    assert_eq!(arrived.len(), before + 1, "{:?}: one mail", run.form);
    assert_eq!(arrived[before].to, [TO], "{:?}: one recipient", run.form);
}

/// Case 4. A service may put its own number in the place of ours, when it says so and names it.
async fn the_number_and_the_way_out_arrive(run: &Run<'_>) {
    let mut mail = run.mail();
    let way_out = [
        ("List-Unsubscribe", "<https://pinler.example.com/u/1>"),
        ("List-Unsubscribe-Post", "List-Unsubscribe=One-Click"),
    ];
    let header = |(name, value)| Header::new(name, value).expect("a header");
    mail.headers = way_out.map(header).to_vec();
    let ours = mail.message_id.clone();
    let sent = run.sent(mail).await;
    let arrived = last(run);
    let form = run.form;
    assert_eq!(
        arrived.message_id,
        sent.message_id.as_str(),
        "{form:?}: the answer names the number that went out"
    );
    if run.can.keeps_message_id {
        assert_eq!(sent.message_id, ours, "{form:?}: our number is kept");
    }
    for (name, value) in way_out {
        let is_it =
            |(one, held): &&(String, String)| one.eq_ignore_ascii_case(name) && held == value;
        let found = arrived.headers.iter().filter(is_it).count();
        assert_eq!(found, 1, "{form:?}: {name} arrives as it was given");
    }
}

/// Cases 5 and 6.
async fn every_script_and_both_forms_arrive(run: &Run<'_>) {
    let form = run.form;
    let words = "Ægir 日本語 café ";
    let mut mail = run.mail();
    mail.subject = words.chars().cycle().take(199).chain(['!']).collect();
    mail.text = format!("{words}\n\nSecond line.");
    mail.html = Some(format!("<p>{words}</p>"));
    let wanted = mail.clone();
    run.sent(mail).await;
    let arrived = last(run);
    assert_eq!(arrived.subject, wanted.subject, "{form:?}: the subject");
    let as_one_line_end = |text: &str| text.replace("\r\n", "\n").trim_end().to_owned();
    assert_eq!(
        as_one_line_end(&arrived.text),
        wanted.text,
        "{form:?}: text"
    );
    let html = arrived.html.as_deref().map(as_one_line_end);
    assert_eq!(html, wanted.html, "{form:?}: HTML");
    run.sent(run.mail()).await;
    assert_eq!(last(run).html, None, "{form:?}: text alone");
}

/// Cases 7, 8 and 9.
async fn it_refuses_before_it_calls(run: &Run<'_>) {
    let with_header = |name: &str| {
        let mut mail = run.mail();
        mail.headers = vec![Header {
            name: name.to_owned(),
            value: "x".to_owned(),
        }];
        mail
    };
    let mut subject = run.mail();
    "News\r\nBcc: x".clone_into(&mut subject.subject);
    let mut name = run.mail();
    name.from.name = Some("Ada\nBcc: x".to_owned());
    let mut large = run.mail();
    let most = usize::try_from(run.can.largest_mail).expect("a size");
    large.text = "a".repeat(most + 1);
    let calls = run.bench.calls();
    let wrong = [
        ("a reserved header", with_header("Bcc")),
        ("an order to a service", with_header("X-PM-TrackOpens")),
        ("a second address for answers", with_header("Reply-To")),
        ("a line break in the subject", subject),
        ("a line break in the name", name),
        ("a mail that is too large", large),
    ];
    for (what, mail) in wrong {
        let error = run.send(mail).await.expect_err("a refusal");
        // A header like that cannot be read from JSON either, so the form refuses it with a code of its own.
        let is_refused = error.kind == Failure::Permanent;
        assert!(is_refused, "{:?}: {what}: {error:?}", run.form);
    }
    assert_eq!(run.bench.calls(), calls, "{:?}: nothing left", run.form);
}

/// Case 10.
async fn every_stream_reaches_its_own(run: &Run<'_>) {
    for stream in run.can.streams.clone() {
        let mut mail = run.mail();
        mail.stream = stream;
        run.sent(mail).await;
        assert_eq!(last(run).stream, stream, "{:?}: the stream", run.form);
    }
}

/// Case 11.
async fn it_says_when_nobody_answers(run: &Run<'_>) {
    assert!(run.bench.next(ServiceAnswer::NotReached), "every service");
    let error = run.send(run.mail()).await.expect_err("nobody answers");
    let read = (&*error.code, error.kind);
    let expected = (codes::NOT_REACHED, Failure::Retry);
    assert_eq!(read, expected, "{:?}: nothing left", run.form);
}

/// Cases 12 to 16.
async fn every_code_has_its_kind(run: &Run<'_>) {
    let asked = MEANINGS.iter().map(|(code, _)| *code);
    let of_no_service = [codes::NOT_REACHED, codes::NO_PLACE, codes::OUTCOME_UNKNOWN];
    let from_the_service = asked.filter(|code| !of_no_service.contains(code));
    for code in from_the_service {
        let meaning = meaning_of(code).expect("a code of the seam");
        let may_wait = meaning == Meaning::TryAgain;
        let pause = (may_wait && run.bench.asks_for_pauses()).then_some(30);
        if !run.bench.next(ServiceAnswer::Code(code, pause)) {
            assert!(!EVERYWHERE.contains(&code), "every service has {code}");
            continue;
        }
        let error = run.send(run.mail()).await.expect_err("a refusal");
        assert_eq!(error.code, code, "{:?}", run.form);
        let kind = match meaning {
            Meaning::TryAgain => Failure::Retry,
            Meaning::StopThisMail | Meaning::NotKnown => Failure::Permanent,
            Meaning::StopThisSender => Failure::Halt,
        };
        assert_eq!(error.kind, kind, "{:?}: {code}", run.form);
        if may_wait {
            assert_eq!(
                error.wait_seconds, pause,
                "{:?}: the pause of the service, and none it did not ask for",
                run.form
            );
        }
        if kind == Failure::Halt {
            let has_sentence = error.person.is_some_and(|text| !text.trim().is_empty());
            assert!(has_sentence, "{:?}: {code} says what to do", run.form);
        }
    }
}

/// Case 17.
async fn a_lost_answer_makes_no_second_mail(run: &Run<'_>) {
    assert!(run.bench.next(ServiceAnswer::LoseAnswer), "every service");
    let calls = run.bench.calls();
    let error = run.send(run.mail()).await.expect_err("a lost answer");
    let settled = Resend::Never
        .settle::<()>(Err(error))
        .expect_err("an error");
    let read = (&*settled.code, settled.kind);
    let expected = (codes::OUTCOME_UNKNOWN, Failure::Permanent);
    assert_eq!(read, expected, "{:?}: nobody knows", run.form);
    assert_eq!(run.bench.calls(), calls + 1, "{:?}: one call", run.form);
}

/// Case 18.
async fn a_repeat_is_as_safe_as_it_says(run: &Run<'_>) {
    let mail = run.mail();
    let before = run.bench.arrived().len();
    let first = run.sent(mail.clone()).await;
    if run.can.repeats == Repeats::NotSafe {
        return;
    }
    let again = run.sent(mail).await;
    assert_eq!(first, again, "{:?}: the same answer", run.form);
    let made = run.bench.arrived().len() - before;
    assert_eq!(made, 1, "{:?}: one mail for one key", run.form);
}

/// Case 19.
async fn it_finds_a_mail_as_it_says(run: &Run<'_>) {
    let mail = run.mail();
    let key = mail.key.clone();
    let sent = run.sent(mail).await;
    let nobody = SendKey::parse("suite-nobody").expect("a key");
    let mut answers = Vec::new();
    for key in [key, nobody] {
        let since = TEST_NOW;
        let answer = run.sender.find(&call(), FindAsk { key, since }).await;
        run.heard(&answer);
        answers.push(answer.expect("an answer"));
    }
    let expected = match run.can.look_up {
        LookUp::CannotSay => [Found::CannotSay, Found::CannotSay],
        LookUp::Finds { .. } => [Found::Sent(sent), Found::NotSent],
    };
    assert_eq!(answers, expected, "{:?}", run.form);
}
