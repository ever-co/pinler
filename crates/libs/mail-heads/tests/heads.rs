// SPDX-License-Identifier: Apache-2.0
//! Stored mails of many systems, read into what their heads say.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at a case it cannot read"
)]

use ever_pinler_mail_heads::{
    Automatic, Facts, HEADS, Outcome, Proof, Returned, TakenInBy, returned,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Stored {
    system: String,
    expected: String,
    heads: Vec<String>,
}

#[derive(Deserialize)]
struct Report {
    system: String,
    expected: Vec<Named>,
    mail: Vec<String>,
}

#[derive(Deserialize)]
struct Named {
    address: String,
    code: Option<String>,
    outcome: String,
    number: Option<String>,
}

fn stored() -> Vec<Stored> {
    serde_json::from_str(include_str!("automatic.json")).expect("the mails")
}

fn reports() -> Vec<Report> {
    serde_json::from_str(include_str!("reports.json")).expect("the reports")
}

fn mail(lines: &[String]) -> Vec<u8> {
    lines.join("\r\n").into_bytes()
}

#[test]
fn forty_automatic_mails_have_their_kind() {
    let mails = stored();
    assert_eq!(mails.len(), 40);
    for (place, stored) in mails.iter().enumerate() {
        let raw = [mail(&stored.heads), b"\r\n\r\nSECRET text\r\n".to_vec()].concat();
        let facts = Facts::of_mail(&raw, TakenInBy::Unknown);
        let kind = facts.automatic.map(|kind| match kind {
            Automatic::Away => "away",
            Automatic::Received => "received",
            Automatic::DeliveryReport => "delivery-report",
            Automatic::MailingList => "mailing-list",
        });
        assert_eq!(
            kind,
            Some(stored.expected.as_str()),
            "{place}: {}",
            stored.system
        );
        assert_eq!(
            facts.number,
            Some(format!("<auto-{}@mx.example.org>", place + 1))
        );
        let pairs = stored
            .heads
            .iter()
            .map(|head| head.split_once(':').expect("a head"));
        assert_eq!(
            Facts::of(pairs, TakenInBy::Unknown),
            facts,
            "{place}: {}",
            stored.system
        );
    }
}

#[test]
fn a_mail_of_a_person_is_not_automatic() {
    for heads in [
        &[][..],
        &[("Auto-Submitted", "no")],
        &[
            ("Auto-Submitted", " No "),
            ("Return-Path", "<ines@example.org>"),
        ],
        &[("Auto-Submitted", "no (a person)")],
        &[("Auto-Submitted", "")],
        &[("Auto-Submitted", "no"), ("Precedence", "bulk")],
        &[("Precedence", "normal"), ("List-Id", "<club.example.org>")],
        &[("X-Auto-Response-Suppress", "None")],
        &[("List-Id", "<club.example.org>")],
        &[
            ("Subject", "Automatic reply: I am out of office"),
            ("X-Autoreply", "yes"),
        ],
        &[
            ("From", "mailer-daemon@example.org"),
            ("Subject", "Undelivered mail"),
        ],
        &[(
            "Content-Type",
            "multipart/mixed; boundary=a; report-type=delivery-status",
        )],
        &[("Content-Type", "text/report; report-type=delivery-status")],
        &[("Content-Type", "report")],
    ] {
        assert_eq!(
            Facts::of(heads.iter().copied(), TakenInBy::Unknown).automatic,
            None,
            "{heads:?}"
        );
    }
}

/// Old programs say nothing about themselves, and ask the programs of others not to answer.
#[test]
fn a_mail_that_wants_no_answer_of_a_program_is_automatic() {
    for (name, value, kind) in [
        ("Precedence", "bulk", Automatic::Received),
        ("Precedence", "Junk", Automatic::Received),
        ("Precedence", "auto_reply", Automatic::Away),
        ("Precedence", "list", Automatic::MailingList),
        ("X-Auto-Response-Suppress", "All", Automatic::Received),
        (
            "X-Auto-Response-Suppress",
            "OOF, AutoReply",
            Automatic::Received,
        ),
    ] {
        let facts = Facts::of([(name, value)], TakenInBy::Unknown);
        assert_eq!(facts.automatic, Some(kind), "{name}: {value}");
    }
}

#[test]
fn an_answer_names_its_mails_the_direct_one_first() {
    let answers = |direct, older| {
        Facts::of(
            [("in-reply-to", direct), ("REFERENCES", older)],
            TakenInBy::Unknown,
        )
        .answers
    };
    assert_eq!(
        answers("<c@x>", "<a@x>\r\n <b@x>\r\n\t<c@x>"),
        ["<c@x>", "<b@x>", "<a@x>"]
    );
    assert_eq!(answers("", "<a@x> <b@x>"), ["<b@x>", "<a@x>"]);
    assert_eq!(
        answers("<b@x> (Ana's letter of <today>)", ""),
        ["<b@x>", "<today>"]
    );
    assert_eq!(answers("b@x", "<a@x><c@x>"), ["<b@x>", "<c@x>", "<a@x>"]);
    assert_eq!(answers("Your letter of Friday", "a, b"), [""; 0]);
    assert_eq!(
        answers("=?utf-8?q?=3Cletter-1=40example=2Ecom=3E?=", ""),
        ["<letter-1@example.com>"]
    );
    assert_eq!(answers("<é@x> <a\u{1}@x> <a b@x> <>", ""), [""; 0]);
    let long = format!("<{}@x>", "a".repeat(997));
    assert_eq!(answers(&long, ""), [""; 0]);

    let many: Vec<_> = (1..=200).map(|number| format!("<{number}@x>")).collect();
    let found = answers("<150@x>", &many.join(" "));
    assert_eq!(found.len(), 50);
    assert_eq!(found[..3], ["<150@x>", "<200@x>", "<199@x>"]);
}

#[test]
fn of_a_head_that_stands_twice_the_first_counts() {
    let facts = Facts::of(
        [("Message-ID", "<1@x>"), ("Message-Id", "<2@x>")],
        TakenInBy::Unknown,
    );
    assert_eq!(facts.number.as_deref(), Some("<1@x>"));
    let facts = Facts::of_mail(
        b"Message-ID: <1@x>\nMessage-ID: <2@x>\n\nIn-Reply-To: <3@x>\n",
        TakenInBy::Unknown,
    );
    assert_eq!(facts.number.as_deref(), Some("<1@x>"));
    assert_eq!(facts.answers, [""; 0]);
}

fn proof(from: &str, results: &[&str], taken_in_by: TakenInBy<'_>) -> Proof {
    let results = results
        .iter()
        .map(|results| ("Authentication-Results", *results));
    Facts::of([("From", from)].into_iter().chain(results), taken_in_by).proof
}

#[test]
fn only_the_receiving_server_says_who_is_proven() {
    let proof = |from, results: &[&str]| proof(from, results, TakenInBy::AlwaysWrites);
    let ana = "Ana <Ana@Example.com>";
    for (results, expected) in [
        (
            "mx.example.org; dmarc=pass header.from=example.com",
            Proof::Proven,
        ),
        (
            "mx.example.org; dmarc=pass (p=REJECT sp=REJECT) header.from=example.com",
            Proof::Proven,
        ),
        (
            "mx.example.org 1;\r\n\tspf=fail smtp.mailfrom=a@other.example;\r\n\tdmarc = pass",
            Proof::Proven,
        ),
        (
            "mx.example.org; dmarc=fail (p=none dis=none) header.from=example.com",
            Proof::Forged,
        ),
        (
            "mx.example.org; DKIM=pass header.d=example.com; DMARC=FAIL header.from=example.com",
            Proof::Forged,
        ),
        // Some servers leave out their own name.
        (
            "spf=pass (sender IP is 203.0.113.9) smtp.mailfrom=example.com; dmarc=pass action=none",
            Proof::Proven,
        ),
        (
            "mx; dmarc=none; dkim=pass (1; 2 \"x\") header.i=@example.com header.s=k",
            Proof::Proven,
        ),
        (
            "mx; dkim=fail header.d=example.com; dkim=pass header.d=example.com",
            Proof::Proven,
        ),
        (
            "mx; spf=pass smtp.mailfrom=bounce@example.com",
            Proof::Proven,
        ),
        (
            "mx; dkim=pass header.d=other.example; spf=pass smtp.mailfrom=other.example",
            Proof::NotSaid,
        ),
        ("mx; dkim=pass header.d=badexample.com", Proof::NotSaid),
        ("mx; dkim=pass header.d=ample.com", Proof::NotSaid),
        ("mx; dkim=pass", Proof::NotSaid),
        (
            "mx; spf=fail smtp.mailfrom=example.com; dkim=fail header.d=example.com",
            Proof::NotSaid,
        ),
        (
            "mx; dmarc=temperror header.from=example.com",
            Proof::NotSaid,
        ),
        // Another sender was looked at than the one that is shown.
        ("mx; dmarc=pass header.from=other.example", Proof::NotSaid),
        ("mx; none", Proof::NotSaid),
        ("mx (dmarc=pass); x=\"; dmarc=pass\"", Proof::NotSaid),
        ("", Proof::NotSaid),
    ] {
        assert_eq!(proof(ana, &[results]), expected, "{results}");
    }
    let below = "ana@mail.example.com";
    assert_eq!(
        proof(below, &["mx; dkim=pass header.d=example.com"]),
        Proof::Proven
    );

    // The second head came with the mail, so its sender wrote it.
    let own = "mx.example.org; dmarc=pass header.from=example.com";
    assert_eq!(
        proof(ana, &["mx.example.org; dmarc=fail", own]),
        Proof::Forged
    );
    assert_eq!(proof(ana, &["mx.example.org; none", own]), Proof::NotSaid);
    for from in ["", "Ana", "ana@example.com, eva@example.com"] {
        assert_eq!(proof(from, &[own]), Proof::NotSaid, "{from}");
    }
    assert_eq!(proof(ana, &[]), Proof::NotSaid);
}

/// Everybody can write results into a mail before it is sent.
#[test]
fn results_of_the_sender_prove_nothing() {
    const PASSED: &str = "mx.example.org; dmarc=pass header.from=example.com";
    const FAILED: &str = "mx.example.org; dmarc=fail header.from=example.com";
    const OWN: &str = "mx.sender.example; dmarc=pass header.from=example.com";
    const NO_NAME: &str = "dkim=pass header.d=example.com; dmarc=pass action=none";
    let named = TakenInBy::Named(&["mx.example.net", "MX.example.org"]);
    let (always, unknown) = (TakenInBy::AlwaysWrites, TakenInBy::Unknown);
    for (results, taken_in_by, expected) in [
        // The server wrote none, so those of the sender stand on top.
        (&[OWN][..], named, Proof::NotSaid),
        (&[NO_NAME], named, Proof::NotSaid),
        (&[OWN], unknown, Proof::NotSaid),
        (&[NO_NAME], unknown, Proof::NotSaid),
        (&[PASSED], unknown, Proof::NotSaid),
        // The right ones above those of the sender.
        (&[PASSED, OWN], named, Proof::Proven),
        (&[FAILED, OWN], named, Proof::Forged),
        (&[FAILED, PASSED], named, Proof::Forged),
        (&["dmarc=fail action=none", OWN], always, Proof::Forged),
        (&["dmarc=none action=none", OWN], always, Proof::NotSaid),
        (&[NO_NAME, FAILED], always, Proof::Proven),
        (&[FAILED, OWN], unknown, Proof::Forged),
        // And below them.
        (&[OWN, FAILED], named, Proof::Forged),
        (&[NO_NAME, OWN, FAILED, PASSED], named, Proof::Forged),
        (&[OWN, PASSED], named, Proof::Proven),
        // A name counts only in front and as a whole.
        (&["mx.example.org 1; dmarc=pass"], named, Proof::Proven),
        (&["(a; b) mx.example.org; dmarc=pass"], named, Proof::Proven),
        (&["x; mx.example.org; dmarc=pass"], named, Proof::NotSaid),
        (&["x (mx.example.org); dmarc=pass"], named, Proof::NotSaid),
        (
            &["mx.example.org.sender.example; dmarc=pass"],
            named,
            Proof::NotSaid,
        ),
        (&["not-mx.example.org; dmarc=pass"], named, Proof::NotSaid),
        (&["; dmarc=pass"], named, Proof::NotSaid),
        (&[""], named, Proof::NotSaid),
        (&[PASSED], TakenInBy::Named(&[]), Proof::NotSaid),
    ] {
        let found = proof("ana@example.com", results, taken_in_by);
        assert_eq!(found, expected, "{results:?} {taken_in_by:?}");
    }
}

/// For good stops every mail to the person, so the code has to speak of the address.
#[test]
fn few_codes_are_for_good() {
    let outcome = |code: &str| {
        let report = format!(
            "Content-Type: multipart/report; boundary=a\r\n\r\n--a\r\n\
             Content-Type: message/delivery-status\r\n\r\nReporting-MTA: dns; mx.example.org\r\n\r\n\
             Final-Recipient: rfc822; ana@example.com\r\nAction: failed\r\nStatus: {code}\r\n\r\n--a--\r\n"
        );
        let found = returned(report.as_bytes());
        assert_eq!(found.len(), 1, "{code}");
        found[0].outcome
    };
    for code in [
        "5.1.1", "5.1.2", "5.1.3", "5.1.6", "5.1.10", "5.2.1", "5.4.4",
    ] {
        assert_eq!(outcome(code), Outcome::ForGood, "{code}");
    }
    for code in [
        "5.0.0", "5.1.0", "5.1.7", "5.1.8", "5.2.0", "5.2.2", "5.4.1", "5.7.1", "5.7.26", "4.1.1",
        "4.4.7", "550",
    ] {
        assert_eq!(outcome(code), Outcome::ForNow, "{code}");
    }
}

#[test]
fn twenty_five_reports_give_address_code_and_number() {
    let reports = reports();
    assert_eq!(reports.len(), 25);
    for (place, report) in reports.iter().enumerate() {
        let found = returned(&mail(&report.mail));
        let expected: Vec<_> = report
            .expected
            .iter()
            .map(|named| Returned {
                address: named.address.clone(),
                code: named.code.clone(),
                outcome: match named.outcome.as_str() {
                    "for good" => Outcome::ForGood,
                    "for now" => Outcome::ForNow,
                    "still trying" => Outcome::StillTrying,
                    other => panic!("{other}"),
                },
                number: named.number.clone(),
            })
            .collect();
        assert_eq!(found, expected, "{place}: {}", report.system);
    }
}

/// Every stored mail has the word in its subject and its texts, in the names of people and in the words of servers.
#[test]
fn nothing_gives_back_a_subject_or_a_text() {
    let mails = stored().into_iter().map(|stored| {
        let text = ["", "SECRET text", ""].map(str::to_owned);
        mail(&[stored.heads, text.to_vec()].concat())
    });
    let reports = reports().into_iter().map(|report| mail(&report.mail));
    for raw in mails.chain(reports) {
        let given = format!(
            "{:?} {:?}",
            Facts::of_mail(&raw, TakenInBy::Unknown),
            returned(&raw)
        );
        assert!(!given.contains("SECRET"), "{given}");
    }
    assert!(!HEADS.contains(&"Subject"));
}

#[test]
fn a_mail_without_the_marks_of_a_report_gives_nothing() {
    for report in reports() {
        let raw = String::from_utf8(mail(&report.mail)).expect("text");
        let at = raw
            .to_lowercase()
            .find("multipart/report")
            .expect("the mark");
        let other = format!(
            "{}multipart/mixed{}",
            &raw[..at],
            &raw[at + "multipart/report".len()..]
        );
        let is_from_server = Facts::of_mail(other.as_bytes(), TakenInBy::Unknown).automatic
            == Some(Automatic::DeliveryReport);
        // An empty address for answers and the name of a server are marks too.
        assert!(is_from_server, "{}", report.system);
        let other = other.replace("Return-Path: <>", "Return-Path: <a@example.org>");
        assert_eq!(returned(other.as_bytes()), [], "{}", report.system);
    }
    assert_eq!(returned(b""), []);
    assert_eq!(
        returned(b"Content-Type: multipart/report; boundary=a\r\n\r\n--a--"),
        []
    );
}

/// Whatever a mail holds, reading it ends and takes only what fits.
#[test]
fn broken_and_huge_mails_are_read_to_their_limit() {
    let mut seed = 7_u64;
    let mut next = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).expect("a number") % below
    };
    for report in reports() {
        let whole = mail(&report.mail);
        for end in (0..whole.len()).step_by(7) {
            returned(&whole[..end]);
        }
        for _ in 0..200 {
            let mut broken = whole.clone();
            for _ in 0..8 {
                let at = next(broken.len());
                broken[at] = u8::try_from(next(256)).expect("a byte");
            }
            returned(&broken);
        }
    }

    let numbers = "<a@example.com> ".repeat(1 << 20);
    let huge = format!("Message-ID: <1@x>\r\nReferences: {numbers}\r\n\r\n");
    let facts = Facts::of_mail(huge.as_bytes(), TakenInBy::Unknown);
    assert_eq!(facts.number.as_deref(), Some("<1@x>"));
    assert_eq!(facts.answers, ["<a@example.com>"]);

    let mut many = b"Content-Type: multipart/report; boundary=a\r\n\r\n--a\r\n\
        Content-Type: message/delivery-status\r\n\r\n"
        .to_vec();
    many.extend(b"Final-Recipient: rfc822; a@x\r\nAction: failed\r\n\r\n".repeat(100_000));
    assert_eq!(returned(&many).len(), 50);

    let deep = "Content-Type: multipart/report; boundary=a\r\n\r\n--a\r\n".repeat(20_000);
    assert_eq!(returned(deep.as_bytes()), []);
}
