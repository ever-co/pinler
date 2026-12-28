// SPDX-License-Identifier: Apache-2.0
//! A row becomes the answer it became before. The old recording kept one prospect, one first message and the usual
//! settings for every thread.

use ever_pinler_golden_cases::{GoldenError, cases, check};

use crate::domain::old_rows::{Moment, Row, with_old_ids};
use crate::domain::pitches::view::ProspectLabel;
use crate::domain::threads::timing::{FollowUpSettings, ThreadTiming};
use crate::domain::threads::view::{FollowUpView, ReplyView, ReportLine, ThreadView};

fn thread(row: &Row, now: Moment) -> ThreadView {
    let timing = ThreadTiming {
        state: row.get("state"),
        follow_ups_sent: row.get("followUpsSent"),
        last_outgoing_at: row.time_if_any("lastOutgoingAt"),
    };
    ThreadView {
        id: row.id("id"),
        prospect_id: row.id("prospectId"),
        prospect: ProspectLabel {
            address: "https://salon-notes.example.org/best".to_owned(),
            host: "salon-notes.example.org".to_owned(),
            title: None,
        },
        opening_pitch_id: row.id("openingPitchId"),
        recipient: row.get("recipient"),
        recipient_name: row.get("recipientName"),
        subject: "One more app".to_owned(),
        target_url: "https://chairbook.example.com/".to_owned(),
        state: timing.state,
        reasons: row.get("reasons"),
        follow_ups_sent: timing.follow_ups_sent,
        follow_up: FollowUpView::new(&timing, FollowUpSettings::DEFAULT, now.0),
        last_outgoing_at: timing.last_outgoing_at,
        last_incoming_at: row.time_if_any("lastIncomingAt"),
        note: row.get("note"),
        placement_url: row.get("placementUrl"),
        placement_checked_at: row.time_if_any("placementCheckedAt"),
        placement_problem: row.get("placementProblem"),
        revision: row.get("revision"),
        created_at: row.time("createdAt"),
        updated_at: row.time("updatedAt"),
    }
}

#[test]
fn a_thread_reads_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/thread-view"),
        |(row, now): (Row, Moment)| with_old_ids(&thread(&row, now)),
    )
}

#[test]
fn a_reply_reads_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/reply-view"), |(row,): (Row,)| {
        with_old_ids(&ReplyView {
            id: row.id("id"),
            thread_id: row.id("threadId"),
            text: row.get("text"),
            received_at: row.time("receivedAt"),
            origin: row.get("origin"),
            requests: row.get("requests"),
            created_at: row.time("createdAt"),
        })
    })
}

#[test]
fn a_line_of_the_report_reads_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/report-line"), |(entry,): (Row,)| {
        let row: Row = entry.get("thread");
        with_old_ids(&ReportLine {
            thread_id: row.id("id"),
            prospect_id: row.id("prospectId"),
            page: entry.get("address"),
            host: entry.get("host"),
            title: entry.get("title"),
            recipient: row.get("recipient"),
            state: row.get("state"),
            sent_at: entry.time_if_any("sentAt"),
            follow_ups_sent: row.get("followUpsSent"),
            last_reply_at: row.time_if_any("lastIncomingAt"),
            placement_url: row.get("placementUrl"),
            placement_checked_at: row.time_if_any("placementCheckedAt"),
            placement_problem: row.get("placementProblem"),
            updated_at: row.time("updatedAt"),
        })
    })
}
