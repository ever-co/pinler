// SPDX-License-Identifier: Apache-2.0
//! The records an alert can name.

use ever_pinler_golden_cases::{GoldenError, cases, check};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::{RecordRun, RunId};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::domain::old_rows::Moment;
use crate::domain::pitches::kinds::PitchOrigin;
use crate::domain::threads::kinds::PitchPurpose;
use crate::domain::threads::notices::{
    OUTREACH_REPLY, PITCH_DRAFT, PLACEMENT_CHECK, Seen, drafted, mention_live, mention_removed,
    needs_you,
};
use crate::domain::threads::requests::ReplyRequest;

/// What happened, told apart by what the old record named.
#[derive(Deserialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
enum Happened {
    Reply {
        thread_id: String,
        reply_id: String,
        requests: Vec<ReplyRequest>,
    },
    Draft {
        pitch_id: String,
        revision: u32,
        purpose: PitchPurpose,
        writer: PitchOrigin,
    },
    Mention {
        thread_id: String,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct About {
    project_id: String,
    url: String,
    observed_at: Moment,
}

/// The run the old code stored for a record. The research module makes the series from its key.
fn stored(record: &RecordRun, project: &str) -> Value {
    let series = Sha256::digest(format!("pinler:{}", record.series_key));
    let series: Vec<String> = series.iter().map(|byte| format!("{byte:02x}")).collect();
    json!([{
        "projectId": project, "providerId": "pinler", "capability": record.capability, "input": record.input,
        "series": series.concat(), "status": "completed", "observations": record.observations,
        "startedAt": Moment(record.at), "completedAt": Moment(record.at),
    }])
}

#[test]
fn a_notice_is_recorded_as_before() -> Result<(), GoldenError> {
    let read = |event: &Value| serde_json::from_value(event.clone());
    check(cases!("mentions/outreach-notices"), |(event,): (Value,)| {
        let about: About = serde_json::from_value(event.clone()).expect("what every record has");
        let seen = Seen {
            run: RunId(Uuid::nil()),
            project: ProjectId::from(Uuid::nil()),
            at: about.observed_at.0,
        };
        let record = match read(&event).expect("a record") {
            Happened::Reply {
                thread_id,
                reply_id,
                requests,
            } => needs_you(seen, &thread_id, &reply_id, &about.url, &requests),
            Happened::Draft {
                pitch_id,
                revision,
                purpose,
                writer,
            } => drafted(seen, &pitch_id, revision, purpose, writer, &about.url),
            Happened::Mention { thread_id } => match event.get("problem") {
                Some(problem) => mention_removed(seen, &thread_id, &about.url, problem.as_str()),
                None => mention_live(seen, &thread_id, &about.url),
            },
        };
        record.check().expect("a record the research module takes");
        stored(&record, &about.project_id)
    })
}

/// The words of the triggers stand in the calls of the old code, which the recording does not hold.
#[test]
fn a_notice_raises_the_alert_it_raised_before() {
    let seen = Seen {
        run: RunId(Uuid::nil()),
        project: ProjectId::from(Uuid::nil()),
        at: time::OffsetDateTime::UNIX_EPOCH,
    };
    let page = "https://notes.example.org/best";
    let records = [
        needs_you(seen, "t", "r", page, &[]),
        drafted(seen, "p", 1, PitchPurpose::Pitch, PitchOrigin::Agent, page),
        mention_live(seen, "t", page),
        mention_removed(seen, "t", page, None),
    ];
    let raised = records.map(|record| record.trigger.unwrap_or_default());
    assert_eq!(
        raised,
        [
            "outreach-needs-you",
            "pitch-drafted",
            "mention-live",
            "mention-removed"
        ]
    );
}

#[test]
fn the_records_have_the_operations_they_had_before() -> Result<(), GoldenError> {
    check(cases!("mentions/outreach-notice-names"), |[]: [(); 0]| {
        json!({
            "outreachReply": OUTREACH_REPLY, "pitchDraft": PITCH_DRAFT, "placementCheck": PLACEMENT_CHECK,
        })
    })
}
