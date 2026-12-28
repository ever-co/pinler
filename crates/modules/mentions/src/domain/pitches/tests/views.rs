// SPDX-License-Identifier: Apache-2.0
//! A row becomes the answer it became before.

use ever_pinler_golden_cases::{GoldenError, cases, check};
use ever_pinler_page_text::ContactPoint;

use crate::domain::old_rows::{Row, with_old_ids};
use crate::domain::pitches::kinds::WriteState;
use crate::domain::pitches::message::is_approved;
use crate::domain::pitches::view::{
    ContactPointView, ContactsView, PitchView, ProspectLabel, SenderView, WritingView,
};

fn writing(row: &Row) -> Option<WritingView> {
    let state: Option<WriteState> = row.get("writeState");
    state.map(|state| WritingView {
        state,
        writer_id: row.get("writerId"),
        error: row.get("writeError"),
        model: row.get("writeModel"),
        input_tokens: row.get("writeInputTokens"),
        output_tokens: row.get("writeOutputTokens"),
        requested_at: row.time_if_any("writeRequestedAt"),
        started_at: row.time_if_any("writeStartedAt"),
        finished_at: row.time_if_any("writeFinishedAt"),
    })
}

fn pitch(row: &Row, prospect: &Row) -> PitchView {
    let content_hash: String = row.get("contentHash");
    let approved_hash: Option<String> = row.get("approvedHash");
    PitchView {
        id: row.id("id"),
        prospect_id: row.id("prospectId"),
        prospect: ProspectLabel {
            address: prospect.get("address"),
            host: prospect.get("host"),
            title: prospect.get("title"),
        },
        kind: row.get("kind"),
        state: row.get("state"),
        recipient: row.get("recipient"),
        recipient_name: row.get("recipientName"),
        target_url: row.get("targetUrl"),
        subject: row.get("subject"),
        body: row.get("body"),
        footer: row.get("footer"),
        consent_region: row.get("consentRegion"),
        checks: row.get("checks"),
        approved: is_approved(approved_hash.as_deref(), &content_hash),
        content_hash,
        approved_at: row.time_if_any("approvedAt"),
        revision: row.get("revision"),
        origin: row.get("origin"),
        writing: writing(row),
        sent_at: row.time_if_any("sentAt"),
        sent_via: row.get("sentVia"),
        sent_note: row.get("sentNote"),
        skip_reason: row.get("skipReason"),
        page_read: row.get::<Option<String>>("pageText").is_some(),
        site_written_at: None,
        thread_id: None,
        purpose: row.get("purpose"),
        created_at: row.time("createdAt"),
        updated_at: row.time("updatedAt"),
    }
}

#[test]
fn a_pitch_reads_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/pitch-view"),
        |(row, prospect): (Row, Row)| with_old_ids(&pitch(&row, &prospect)),
    )
}

#[test]
fn the_contacts_of_a_page_read_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/contacts-view"), |(row,): (Row,)| {
        let contacts: Option<Vec<ContactPoint>> = row.get("contacts");
        let contacts = contacts.unwrap_or_default();
        with_old_ids(&ContactsView {
            prospect_id: row.id("id"),
            state: row.get("contactsState"),
            checked_at: row.time_if_any("contactsCheckedAt"),
            contacts: contacts.into_iter().map(ContactPointView::from).collect(),
        })
    })
}

#[test]
fn the_sender_of_a_project_reads_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/sender-view"), |(row,): (Option<Row>,)| {
        SenderView::new(row.and_then(|row| row.get("sender")))
    })
}
