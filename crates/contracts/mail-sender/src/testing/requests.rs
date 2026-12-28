// SPDX-License-Identifier: Apache-2.0
//! Cases 21 to 24: what the service tells later.

use std::collections::HashSet;

use ever_pinler_core::contract::Answer;
use ever_pinler_test_utils::TEST_NOW;
use time::{Duration, OffsetDateTime};

use super::bench::{FaultyRequest, TellAbout, ToldKind};
use super::conformance::{Run, call};
use crate::failure::codes;
use crate::proof::CALLBACK_WITH_MAIL_BYTES;
use crate::{About, CallbackProof, CallbackRead, RawRequest, ReportId, ReportKind, SentMail};

pub(super) async fn all(run: &Run<'_>) {
    let mail = run.mail();
    let key = mail.key.clone();
    let sent = run.sent(mail).await;
    let Some(proof) = run.can.callback else {
        assert_nothing_is_sent(run, &sent);
        return;
    };
    let mine = [About::Key(key), About::ServiceId(sent.service_id.clone())];
    let mut marks = Vec::new();
    for kind in &run.can.reports {
        marks.extend(it_reads_a_report(run, *kind, &sent, &mine).await);
    }
    let different: HashSet<&str> = marks.iter().map(ReportId::as_str).collect();
    let form = run.form;
    assert_eq!(different.len(), marks.len(), "{form:?}: a mark for each");
    it_leaves_out_what_it_does_not_know(run, &sent).await;
    it_takes_a_mail_in(run, &sent).await;
    a_wrong_proof_reads_nothing(run, &sent).await;
    it_refuses_what_is_old_large_or_unreadable(run, &sent, proof).await;
}

fn assert_nothing_is_sent(run: &Run<'_>, sent: &SentMail) {
    let delivered = ToldKind::Report(ReportKind::Delivered);
    let request = run.bench.request(told(delivered, sent, TEST_NOW));
    assert!(request.is_none(), "{:?}: it says it sends none", run.form);
}

const fn told(kind: ToldKind, mail: &SentMail, at: OffsetDateTime) -> TellAbout<'_> {
    TellAbout { kind, mail, at }
}

async fn read(run: &Run<'_>, request: RawRequest) -> Answer<CallbackRead> {
    let answer = run.sender.read_callback(&call(), request).await;
    if answer.as_ref().map_or(true, |read| read.mails.is_empty()) {
        run.heard(&answer);
    }
    answer
}

/// Case 21, and that a report which comes twice has one id. Gives back the mark by which the request counts once.
async fn it_reads_a_report(
    run: &Run<'_>,
    kind: ReportKind,
    sent: &SentMail,
    mine: &[About],
) -> Option<ReportId> {
    let form = run.form;
    let mut marks = Vec::new();
    let mut ids = Vec::new();
    for _ in 0..2 {
        let request = run
            .bench
            .request(told(ToldKind::Report(kind), sent, TEST_NOW));
        let request = request.unwrap_or_else(|| panic!("{kind:?} is in the description"));
        let answer = read(run, request).await.expect("a proven request");
        let [report] = answer.reports.as_slice() else {
            panic!(
                "{form:?}: {kind:?}: one report, not {}",
                answer.reports.len()
            );
        };
        assert_eq!(report.kind, kind, "{form:?}");
        assert_eq!(answer.left_out, 0, "{form:?}: {kind:?} is whole");
        assert!(
            mine.contains(&report.about),
            "{form:?}: {kind:?} names the mail"
        );
        let is_final = kind == ReportKind::BouncedForNow || report.is_final;
        assert!(
            is_final,
            "{form:?}: only a bounce for now may be tried again"
        );
        let status = answer.reply.status;
        assert!(
            (200..300).contains(&status),
            "{form:?}: the answer {status}"
        );
        ids.push(report.id.clone());
        marks.push(answer.counts_once);
    }
    assert_eq!(ids[0], ids[1], "{form:?}: {kind:?} twice is one report");
    assert_eq!(marks[0], marks[1], "{form:?}: a request keeps its mark");
    marks.pop().flatten()
}

/// Case 24, first part. An open leaves nothing behind.
async fn it_leaves_out_what_it_does_not_know(run: &Run<'_>, sent: &SentMail) {
    for kind in [ToldKind::Opened, ToldKind::Unknown] {
        let Some(request) = run.bench.request(told(kind, sent, TEST_NOW)) else {
            continue;
        };
        let answer = read(run, request).await.expect("a proven request");
        let is_empty = answer.reports.is_empty() && answer.mails.is_empty();
        assert!(is_empty, "{:?}: {kind:?} is left out", run.form);
        let is_counted = kind == ToldKind::Opened && answer.left_out > 0;
        assert!(!is_counted, "{:?}: an open is no lost report", run.form);
    }
}

async fn it_takes_a_mail_in(run: &Run<'_>, sent: &SentMail) {
    let request = run.bench.request(told(ToldKind::MailIn, sent, TEST_NOW));
    if !run.can.takes_mail_in {
        assert!(request.is_none(), "{:?}: it takes no mail in", run.form);
        return;
    }
    let request = request.expect("a mail that comes in");
    let answer = read(run, request).await.expect("a proven request");
    let [mail] = answer.mails.as_slice() else {
        panic!("{:?}: one mail, not {}", run.form, answer.mails.len());
    };
    let problems = ever_pinler_mailbox_api::check_mail(mail);
    assert!(problems.is_empty(), "{:?}: {problems:?}", run.form);
}

async fn refused(run: &Run<'_>, what: &str, request: RawRequest) {
    let secret = pieces_of(&request);
    let answer = read(run, request).await;
    let Err(error) = answer else {
        panic!("{:?}: {what} is refused", run.form)
    };
    assert_eq!(
        error.code,
        codes::CALLBACK_REFUSED,
        "{:?}: {what}",
        run.form
    );
    let told = format!("{} {}", error.log, error.person.unwrap_or_default());
    let told_it = secret.iter().any(|piece| told.contains(piece.as_str()));
    assert!(
        !told_it,
        "{:?}: {what}: the error repeats the request",
        run.form
    );
}

/// What an error may not repeat of a request: a value of its headers or its address, and the beginning of its body.
fn pieces_of(request: &RawRequest) -> Vec<String> {
    let body = String::from_utf8_lossy(&request.body.0);
    let beginning = body.trim().chars().take(24).collect();
    let values = request.headers.iter().chain(&request.query);
    let mut pieces: Vec<String> = values.map(|one| one.value.clone()).collect();
    pieces.push(beginning);
    pieces.retain(|piece| piece.len() >= 8);
    pieces
}

/// Case 22.
async fn a_wrong_proof_reads_nothing(run: &Run<'_>, sent: &SentMail) {
    let kind = first_kind(run);
    let faults = [
        FaultyRequest::ChangedByte,
        FaultyRequest::MissingHeader,
        FaultyRequest::OtherSecret,
    ];
    let mut tried = Vec::new();
    for fault in faults {
        let request = run.bench.broken(told(kind, sent, TEST_NOW), fault);
        if let Some(request) = request {
            refused(run, &format!("{fault:?}"), request).await;
            tried.push(fault);
        }
    }
    let other = FaultyRequest::OtherSecret;
    assert!(tried.contains(&other), "{:?}: every service", run.form);
}

/// Case 23, first part, and the end of case 24.
async fn it_refuses_what_is_old_large_or_unreadable(
    run: &Run<'_>,
    sent: &SentMail,
    proof: CallbackProof,
) {
    let kind = first_kind(run);
    if let CallbackProof::Signed { window_minutes } = proof {
        let window = Duration::minutes(i64::from(window_minutes));
        let at_the_edge = run.bench.request(told(kind, sent, TEST_NOW - window));
        let at_the_edge = read(run, at_the_edge.expect("a request")).await;
        assert!(at_the_edge.is_ok(), "{:?}: as old as it may be", run.form);
        let older = TEST_NOW - window - Duration::SECOND;
        let old = run.bench.request(told(kind, sent, older));
        refused(run, "an old request", old.expect("a request")).await;
    }
    let unreadable = run
        .bench
        .request(told(ToldKind::Unreadable, sent, TEST_NOW));
    refused(run, "an unreadable body", unreadable.expect("a request")).await;
    let mut large = run
        .bench
        .request(told(kind, sent, TEST_NOW))
        .expect("a request");
    large.body.0.resize(CALLBACK_WITH_MAIL_BYTES + 1, b' ');
    refused(run, "a request that is too large", large).await;
}

fn first_kind(run: &Run<'_>) -> ToldKind {
    let report = run.can.reports.first();
    report.map_or(ToldKind::MailIn, |kind| ToldKind::Report(*kind))
}
