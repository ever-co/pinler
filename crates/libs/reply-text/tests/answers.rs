// SPDX-License-Identifier: Apache-2.0
//! Answers as mail programs send them, taken apart.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at a case it cannot read"
)]

use std::time::Instant;

use ever_pinler_reply_text::{Parts, away_until, html_to_text};
use serde::Deserialize;
use time::macros::{date, format_description};
use time::{Date, Duration};

#[derive(Deserialize)]
struct Mail {
    program: String,
    language: String,
    text: Option<String>,
    html: Option<String>,
    own: String,
    signature: String,
    quote: Option<String>,
}

#[derive(Deserialize)]
struct Absence {
    text: String,
    sent: String,
    until: Option<String>,
}

fn day(text: &str) -> Date {
    Date::parse(text, format_description!("[year]-[month]-[day]")).expect("a day")
}

/// Programs break the line above a quoted mail where it is long.
fn on_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn mails() -> Vec<Mail> {
    serde_json::from_str(include_str!("mails.json")).expect("the mails")
}

#[test]
fn thirty_answers_come_apart_as_stored() {
    let mails = mails();
    assert_eq!(mails.len(), 30);
    for (place, mail) in mails.into_iter().enumerate() {
        let name = format!("{place}: {}, {}", mail.program, mail.language);
        let text = match (mail.text, mail.html) {
            (Some(text), None) => text,
            (None, Some(html)) => html_to_text(&html),
            _ => panic!("{name}: a mail is text or HTML"),
        };
        for text in [text.clone(), text.replace('\n', "\r\n")] {
            let parts = Parts::of(&text);
            let shown = |text: &str| text.replace('\r', "");
            assert_eq!(shown(parts.own), mail.own, "{name}");
            assert_eq!(shown(parts.signature), mail.signature, "{name}");
            let quote = mail.quote.as_deref();
            assert_eq!(
                parts.quote.is_empty(),
                quote.is_none(),
                "{name}: {}",
                parts.quote
            );
            assert!(
                on_one_line(parts.quote).starts_with(quote.unwrap_or_default()),
                "{name}: {}",
                parts.quote
            );
            // Nothing is lost: what is folded away can be shown.
            let signs = |text: &str| text.chars().filter(|sign| !sign.is_whitespace()).count();
            let all = [parts.own, parts.signature, parts.quote].map(signs);
            assert_eq!(all.iter().sum::<usize>(), signs(&text), "{name}");
        }
    }
}

#[test]
fn what_is_not_certain_is_not_cut() {
    for text in [
        // The own words stand on both sides of the quoted mail.
        "Hi,\n\nOn 26 Mar 2027 at 09:00, Ana <ana@example.com> wrote:\n> Tuesday?\n\nYes.",
        "Hi,\n> Tuesday?\nYes.",
        // Nothing of the person is left.
        "On 26 Mar 2027 at 09:00, Ana <ana@example.com> wrote:\n> Tuesday?",
        "> Tuesday?",
        "-- \nInes",
        // No program wrote these lines.
        "On 5 May she wrote:\n\na long letter.",
        "From: here\nto there it is far.",
        "Subject: x\nTo: y\nDate: z",
    ] {
        let parts = Parts::of(text);
        assert_eq!(
            (parts.own, parts.signature, parts.quote),
            (text, "", ""),
            "{text}"
        );
    }
    let none = Parts::of(" \n ");
    assert_eq!((none.own, none.signature, none.quote), ("", "", ""));
}

#[test]
fn a_line_above_the_head_stays_with_the_own_words() {
    let head = "On Fri, 26 Mar 2027 at 09:00, Ana Silva\n<ana@example.com> wrote:";
    for own in [
        "Thanks!",
        "See you at 5 on Tuesday",
        "On 5 May it is.",
        "Write to tom@example.com",
    ] {
        let text = format!("{own}\n{head}\n> Tuesday?\n");
        let parts = Parts::of(&text);
        assert_eq!(parts.own, own);
        assert!(parts.quote.starts_with(head), "{}", parts.quote);
    }
}

#[test]
fn html_becomes_harmless_text() {
    for (html, text) in [
        ("<p>One</p><p>Two<br>Three</p>", "One\n\nTwo\nThree"),
        ("<div>One</div><div><br></div><div>Two</div>", "One\n\nTwo"),
        ("a&nbsp;&nbsp;b &lt;c&gt; &amp; &#233;\n d", "a b <c> & é d"),
        ("<ul><li>One</li><li><p>Two</p></li></ul>", "- One\n\n- Two"),
        (
            "<table><tr><td>a</td><td>b</td></tr><tr><td>c</td></tr></table>",
            "a b\nc",
        ),
        ("<pre>a\n  b</pre>c", "a\n  b\n\nc"),
        (
            "Hi<blockquote>a<blockquote>b</blockquote></blockquote>",
            "Hi\n\n> a\n>\n> > b",
        ),
        // A script, a form, a picture from outside.
        (
            "a<script>alert('<b>x</b>')</script>b<style>p{}</style><title>t</title>",
            "ab",
        ),
        (
            "<form action=\"https://example.com\">Name <input value=\"x\"><button>Send</button></form>",
            "Name Send",
        ),
        (
            "<img src=\"https://example.com/p.gif\">a<img src=\"cid:1\" alt=\"Our team\">",
            "aOur team",
        ),
        // Hidden text is part of what was sent.
        (
            "a <span style=\"display:none\">hidden</span> <b hidden>too</b>",
            "a hidden too",
        ),
        // A label can say something else than the link does.
        (
            "<a href=\"https://other.example/x\">https://bank.example</a>",
            "https://bank.example (https://other.example/x)",
        ),
        (
            "<a href=\"https://example.com/\">example.com</a>",
            "example.com",
        ),
        (
            "<a href=\"mailto:ana@example.com\">Ana@example.com</a>",
            "Ana@example.com",
        ),
        ("<a href=\"javascript:alert(1)\">click</a>", "click"),
        (
            "<a href=\"https://example.com/1\"><div>One</div></a>two",
            "One\n(https://example.com/1)two",
        ),
        ("<!-- a --><!doctype html>b<a>c", "bc"),
        ("", ""),
    ] {
        assert_eq!(html_to_text(html), text, "{html}");
    }
}

#[test]
fn the_day_until_which_somebody_is_away() {
    let absences: Vec<Absence> =
        serde_json::from_str(include_str!("absences.json")).expect("the sentences");
    assert!(
        absences
            .iter()
            .filter(|absence| absence.until.is_some())
            .count()
            >= 23
    );
    for Absence { text, sent, until } in absences {
        let found = away_until(&text, day(&sent));
        assert_eq!(found, until.as_deref().map(day), "{text}");
    }
}

#[test]
fn an_absence_never_ends_in_the_past() {
    let absences: Vec<Absence> =
        serde_json::from_str(include_str!("absences.json")).expect("the sentences");
    for Absence { text, .. } in absences {
        let mut sent = date!(2026 - 01 - 01);
        while sent < date!(2028 - 03 - 01) {
            if let Some(until) = away_until(&text, sent) {
                assert!(until >= sent, "{text} {sent} {until}");
            }
            sent += Duration::days(1);
        }
        for sent in [Date::MIN, Date::MAX] {
            assert!(
                away_until(&text, sent).is_none_or(|until| until >= sent),
                "{text} {sent}"
            );
        }
    }
}

/// A tag asks whether the line has words yet. That must not cost more the longer the line is.
#[test]
fn many_tags_behind_a_line_of_spaces_take_no_time() {
    let page = format!("<pre>{}{}Yes", " ".repeat(500_000), "<tr>".repeat(120_000));
    let begins = Instant::now();
    assert_eq!(html_to_text(&page).trim(), "Yes");
    // A second is plenty for reading it once, and asking anew at each tag takes minutes.
    assert!(begins.elapsed() < std::time::Duration::from_secs(20));
}

/// Whatever comes in, reading it ends.
#[test]
fn broken_and_huge_answers_are_read() {
    let mut seed = 11_u64;
    let mut next = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).expect("a number") % below
    };
    let pieces = [
        "\n",
        " ",
        ">",
        "-- ",
        ":",
        "@",
        "1",
        "On ",
        " wrote:",
        "From:",
        "Sent:",
        "To:",
        "é",
        "<div>",
        "</div>",
        "<blockquote>",
        "</blockquote>",
        "<a href=\"https://x.example\">",
        "</a>",
        "<li>",
        "<pre>",
        "until ",
        "back ",
        "7",
        "7th",
        " January",
        "/",
        ".",
        "31",
        "2027",
        "Monday",
        "vom ",
        "bis ",
        "-----",
        "<style>",
        "&amp;",
        "\r",
    ];
    for _ in 0..20_000 {
        let text: String = (0..next(30)).map(|_| pieces[next(pieces.len())]).collect();
        let shown = html_to_text(&text);
        for text in [&text, &shown] {
            let parts = Parts::of(text);
            assert!(
                parts.own.len() + parts.signature.len() + parts.quote.len() <= text.len(),
                "{text:?}"
            );
            away_until(text, date!(2027 - 01 - 01));
        }
    }
    for piece in pieces {
        let huge = piece.repeat(2_000_000 / piece.len());
        let shown = html_to_text(&huge);
        assert!(shown.len() < 25_000_000, "{piece:?}");
        Parts::of(&huge);
        away_until(&huge, date!(2027 - 01 - 01));
    }
}
