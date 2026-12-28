// SPDX-License-Identifier: Apache-2.0
//! What the head of a mail says, and its words.

use ever_pinler_mail_api::{Address, MessageId};

use super::bench::{AnswersIn, Attached, Letters, ProvenBy, Returned, Says, Words, Written};
use super::run::Run;
use crate::{
    ATTACHMENTS, Attachment, AutomaticKind, Content, DeliveryOutcome, DeliveryReport, IncomingMail,
    MAX_ANSWERED, MAX_RECIPIENTS, MailText, PART_BYTES, ReportedAddress, SUBJECT_LENGTH,
    SenderProof,
};

/// Words nobody may read: they stand in a mail that came back, or in an attachment.
const PRIVATE: &str = "for your eyes only";

fn number(of: usize) -> MessageId {
    MessageId::new(&format!("older-{of}"), "example.com").expect("a number")
}

fn address(of: usize) -> Address {
    Address::parse(&format!("reader-{of}@example.com")).expect("an address")
}

fn with_words(run: &Run<'_>, words: Words) -> Written {
    Written {
        says: Says::Words(words),
        ..run.mail()
    }
}

fn text_of(run: &Run<'_>, mail: IncomingMail) -> MailText {
    let Content::Text(text) = mail.content else {
        panic!("{:?}: it is no report", run.form);
    };
    text
}

/// Mail programs name it in one head, in the other one or in both.
pub(super) async fn it_says_what_a_mail_answers(run: &Run<'_>) {
    let three: Vec<MessageId> = (0..3).map(number).collect();
    let table = [
        (AnswersIn::Both, three.clone()),
        (AnswersIn::References, three.clone()),
        (AnswersIn::InReplyTo, three[..1].to_vec()),
        (AnswersIn::Both, Vec::new()),
    ];
    for (answers_in, answers) in table {
        let mail = Written {
            answers: answers.clone(),
            answers_in,
            ..run.mail()
        };
        let head = run.reads(&mail).await.head;
        let told = format!("{:?}: {answers_in:?}, the nearest first", run.form);
        assert_eq!(head.answers, answers, "{told}");
    }
}

pub(super) async fn it_says_who_wrote_and_who_got_it(run: &Run<'_>) {
    let form = run.form;
    let mail = Written {
        copies: vec![address(1), address(2)],
        ..run.mail()
    };
    let head = run.reads(&mail).await.head;
    assert_eq!(head.number, mail.number, "{form:?}: its number");
    assert_eq!(head.from, mail.from, "{form:?}: who wrote it");
    let everybody = [mail.to, mail.copies].concat();
    assert_eq!(head.recipients, everybody, "{form:?}: with the copies");
    for name in ["ada@customer.test", "Larsen, Bo (\"sales\")"] {
        let mail = Written {
            from_name: Some(name.to_owned()),
            ..run.mail()
        };
        let head = run.reads(&mail).await.head;
        assert_eq!(head.from, mail.from, "{form:?}: a name is no address");
    }
    let nameless = Written {
        number: None,
        from: None,
        ..run.mail()
    };
    let head = run.reads(&nameless).await.head;
    assert_eq!(head.number, None, "{form:?}: it makes no number up");
    assert_eq!(head.from, None, "{form:?}: it makes no sender up");
}

pub(super) async fn it_names_as_many_as_it_may(run: &Run<'_>) {
    let form = run.form;
    let answers: Vec<MessageId> = (0..MAX_ANSWERED + 5).map(number).collect();
    let to: Vec<Address> = (0..MAX_RECIPIENTS + 5).map(address).collect();
    let mail = Written {
        answers: answers.clone(),
        to: to.clone(),
        ..run.mail()
    };
    let head = run.reads(&mail).await.head;
    let nearest = &answers[..MAX_ANSWERED];
    assert_eq!(head.answers, nearest, "{form:?}: the nearest stay");
    assert_eq!(head.recipients, to[..MAX_RECIPIENTS], "{form:?}: the first");
}

pub(super) async fn each_kind_of_automatic_mail_is_told(run: &Run<'_>) {
    let kinds = [
        AutomaticKind::Away,
        AutomaticKind::Received,
        AutomaticKind::MailingList,
        AutomaticKind::Other,
    ];
    for kind in kinds {
        let mail = Written {
            marks: Some(kind),
            ..run.mail()
        };
        let head = run.reads(&mail).await.head;
        assert_eq!(head.automatic, Some(kind), "{:?}", run.form);
    }
    let sounds_so = Words {
        subject: "Automatic reply: I am away".to_owned(),
        text: Some("We got your message.".to_owned()),
        ..Words::default()
    };
    let head = run.reads(&with_words(run, sounds_so)).await.head;
    let told = "a mail that only sounds automatic is of a person";
    assert_eq!(head.automatic, None, "{:?}: {told}", run.form);
}

pub(super) async fn a_report_comes_without_its_mail(run: &Run<'_>) {
    let form = run.form;
    let about = |of, outcome, code: &str| ReportedAddress {
        address: address(of),
        outcome,
        code: Some(code.to_owned()),
    };
    let report = DeliveryReport {
        returned: Some(number(1)),
        addresses: vec![
            about(1, DeliveryOutcome::Failed, "5.1.1"),
            about(2, DeliveryOutcome::Delayed, "4.4.1"),
        ],
    };
    let mail = Written {
        marks: Some(AutomaticKind::DeliveryReport),
        says: Says::Report(Returned {
            report: report.clone(),
            returned_text: PRIVATE.to_owned(),
        }),
        ..run.mail()
    };
    let read = run.reads(&mail).await;
    let kind = Some(AutomaticKind::DeliveryReport);
    assert_eq!(read.head.automatic, kind, "{form:?}: the head says so");
    assert_eq!(read.content, Content::Report(report), "{form:?}: a report");
}

/// Anybody can write into their own mail that they are proven.
pub(super) async fn only_the_receiving_server_proves_a_sender(run: &Run<'_>) {
    let good = ProvenBy::Receiver { is_good: true };
    let bad = ProvenBy::Receiver { is_good: false };
    let not_said = SenderProof::NotSaid;
    let allowed = [
        (ProvenBy::Nobody, [not_said, not_said]),
        (ProvenBy::Sender, [not_said, not_said]),
        (good, [SenderProof::Proven, not_said]),
        (bad, [SenderProof::Forged, not_said]),
        (
            ProvenBy::ReceiverForAnother,
            [SenderProof::Forged, not_said],
        ),
        (ProvenBy::SenderAsReceiver, [SenderProof::Forged, not_said]),
    ];
    for (proven_by, proofs) in allowed {
        let mail = Written {
            proven_by,
            ..run.mail()
        };
        let proof = run.reads(&mail).await.head.sender_proof;
        let told = format!("{:?}: {proof:?} for {proven_by:?}", run.form);
        assert!(proofs.contains(&proof), "{told}");
    }
}

/// Servers end a line in two ways, and some add an empty one.
fn plain(text: Option<&String>) -> Option<String> {
    text.map(|text| text.replace("\r\n", "\n").trim_end().to_owned())
}

pub(super) async fn every_script_and_every_form_arrives(run: &Run<'_>) {
    let scripts = [
        (Letters::Utf8, "Ægir 日本語 café"),
        (Letters::Latin, "Un café à Nîmes"),
        (Letters::Japanese, "日本語の手紙"),
    ];
    for (letters, script) in scripts {
        let text = Some(format!("{script}\n\nSecond line."));
        let html = Some(format!("<p>{script}</p>"));
        let forms = [(text.clone(), html.clone()), (text, None), (None, html)];
        for (text, html) in forms {
            let words = Words {
                subject: script.to_owned(),
                text,
                html,
                letters,
                attached: Vec::new(),
            };
            let read = run.reads(&with_words(run, words.clone())).await;
            let read = text_of(run, read);
            let told = format!("{:?}: {letters:?}", run.form);
            assert_eq!(read.subject, words.subject, "{told}: the subject");
            assert_eq!(plain(read.text.as_ref()), words.text, "{told}: the text");
            assert_eq!(plain(read.html.as_ref()), words.html, "{told}: the HTML");
            assert!(!read.cut, "{told}: nothing is missing");
        }
    }
}

pub(super) async fn attachments_are_named_and_not_read(run: &Run<'_>) {
    let form = run.form;
    let attached = |of: usize| Attached {
        name: format!("plan {of} für März.txt"),
        kind: "Text/Plain".to_owned(),
        contents: PRIVATE.to_owned(),
    };
    let some: Vec<Attached> = (1..=ATTACHMENTS + 1).map(attached).collect();
    let words = |attached: &[Attached]| Words {
        subject: "Two plans".to_owned(),
        text: Some("Here they are.".to_owned()),
        attached: attached.to_vec(),
        ..Words::default()
    };
    let two = run.reads(&with_words(run, words(&some[..2]))).await;
    // Printing a mail leaves its words out, so it would say nothing.
    let whole = serde_json::to_string(&two).expect("JSON");
    assert!(
        !whole.contains(PRIVATE),
        "{form:?}: nobody reads an attachment"
    );
    let two = text_of(run, two);
    let names: Vec<&str> = two
        .attachments
        .iter()
        .map(|one| one.name.as_str())
        .collect();
    assert_eq!(names, [&some[0].name, &some[1].name], "{form:?}: names");
    let has_sizes = two.attachments.iter().all(|one| one.bytes > 0);
    assert!(has_sizes, "{form:?}: sizes");
    let is_plain = |one: &Attachment| one.kind.as_deref() == Some("text/plain");
    let have_kinds = two.attachments.iter().all(is_plain);
    assert!(have_kinds, "{form:?}: kinds, in small letters");
    let many = text_of(run, run.reads(&with_words(run, words(&some))).await);
    assert_eq!(many.attachments.len(), ATTACHMENTS, "{form:?}: the first");
    assert!(many.cut, "{form:?}: it says that one is not named");
}

/// The first letter takes one byte and all others two, so the limit falls into a letter.
pub(super) async fn what_is_too_long_is_cut(run: &Run<'_>) {
    let form = run.form;
    let long = format!("x{}", "é".repeat(PART_BYTES / 2 + 10));
    let subject: String = "Subject "
        .chars()
        .cycle()
        .take(SUBJECT_LENGTH + 10)
        .collect();
    let all = Words {
        subject: "Long".to_owned(),
        text: Some("Short.".to_owned()),
        ..Words::default()
    };
    let cases = [
        Words {
            subject: subject.clone(),
            ..all.clone()
        },
        Words {
            text: Some(long.clone()),
            ..all.clone()
        },
        Words {
            html: Some(long.clone()),
            ..all
        },
    ];
    for words in cases {
        let read = run.reads(&with_words(run, words.clone())).await;
        let read = text_of(run, read);
        assert!(read.cut, "{form:?}: it says that something is missing");
        let subject = (Some(&words.subject), Some(&read.subject), SUBJECT_LENGTH);
        let text = (words.text.as_ref(), read.text.as_ref(), PART_BYTES);
        let html = (words.html.as_ref(), read.html.as_ref(), PART_BYTES);
        for (whole, part, most) in [subject, text, html] {
            let whole = whole.map_or("", String::as_str);
            let part = part.map_or("", String::as_str).trim_end();
            assert!(whole.starts_with(part), "{form:?}: no letter is broken");
            let is_long_enough = part.len() + 10 >= whole.len().min(most);
            assert!(is_long_enough, "{form:?}: no more is cut than needed");
        }
    }
}
