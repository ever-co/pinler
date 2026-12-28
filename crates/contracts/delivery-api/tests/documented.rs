// SPDX-License-Identifier: Apache-2.0
//! The guide shows the order and the reasons as they stand in the code, and an example that runs.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_delivery_api::testing::{FakeDelivery, finished, test_record};
use ever_pinler_delivery_api::{
    AfterLostAnswer, BlockReason, DeliverySend, NewMessage, Purpose, QueueMessages, STEPS,
    SenderId, ServiceReason, Step, To,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_templates_api::FinishedMessage;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, TEST_NOW, call_in, two_workspaces};
use serde::Serialize;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

// guide: begin
/// Somebody who signed up and has to confirm it.
struct SignUp {
    /// This one request. Whoever signs up again makes another one, also when they are the same member as before.
    request: Uuid,
    project: ProjectId,
    sender: SenderId,
    contact: ContactId,
    record: RecordRef,
    at: OffsetDateTime,
}

/// Queues the mail that asks them to confirm. It leaves when the transaction of the sign-up is kept, and never without it.
async fn ask_to_confirm(
    delivery: &dyn DeliverySend,
    call: &Call,
    transaction: &dyn Transaction,
    sign_up: &SignUp,
    text: FinishedMessage,
) -> Answer<Result<(), Problem>> {
    let purpose = Purpose::Service {
        reason: ServiceReason::ConfirmSignUp,
        asked_at: Some(sign_up.at),
    };
    let message = NewMessage {
        key: format!("subscribers:confirm:{}", sign_up.request),
        project: sign_up.project,
        sender: sign_up.sender,
        to: To::Contact(sign_up.contact),
        purpose,
        message: text,
        record: sign_up.record.clone(),
        group: None,
        not_before: None,
        not_after: Some(sign_up.at + Duration::DAY),
        conversation: None,
        reminds_of: None,
        answers: None,
        older: Vec::new(),
        owner: None,
        after_lost_answer: AfterLostAnswer::SendAgain,
    };
    let messages = vec![message];
    let queued = delivery
        .queue(call, transaction, QueueMessages { messages })
        .await?;
    Ok(queued.map(|_| ()))
}
// guide: end

/// The name of a value as it is written everywhere.
fn name(value: impl Serialize) -> String {
    let written = serde_json::to_value(value).expect("JSON");
    written.as_str().expect("a word").to_owned()
}

/// The table of the steps, as the guide shows it.
fn steps() -> String {
    let row = |(place, step): (usize, Step)| {
        let made = step
            .no_makes_it()
            .map_or("nothing".to_owned(), |state| format!("`{}`", name(state)));
        format!("| {} | `{}` | {made} |", place + 1, name(step))
    };
    let mut lines = vec![
        "| # | Step | A \"no\" makes the message |".to_owned(),
        "|---|---|---|".to_owned(),
    ];
    lines.extend(STEPS.into_iter().enumerate().map(row));
    lines.join("\n")
}

/// The table of the reasons, as the guide shows it.
fn reasons() -> String {
    let purposes = [
        PurposeKind::Service,
        PurposeKind::Marketing,
        PurposeKind::Outreach,
        PurposeKind::Reply,
    ];
    let row = |reason: BlockReason| {
        let marks = purposes.map(|purpose| if reason.blocks(purpose) { "no" } else { "" });
        format!("| `{}` | {} |", name(reason), marks.join(" | "))
    };
    let mut lines = vec![
        "| Reason | service | marketing | outreach | reply |".to_owned(),
        "|---|---|---|---|---|".to_owned(),
    ];
    lines.extend(BlockReason::ALL.map(row));
    lines.join("\n")
}

fn guide() -> String {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/modules.md");
    let guide = std::fs::read_to_string(file).expect("the guide");
    guide.replace("\r\n", "\n")
}

#[test]
fn the_guide_shows_the_steps_and_the_reasons_of_the_code() {
    let guide = guide();
    for table in [steps(), reasons()] {
        assert!(
            guide.contains(&table),
            "docs/modules.md needs this table:\n{table}"
        );
    }
}

#[test]
fn the_guide_shows_the_example_of_this_file() {
    let here = include_str!("documented.rs").replace("\r\n", "\n");
    let (_, from) = here.split_once("// guide: begin\n").expect("the begin");
    let (example, _) = from.split_once("// guide: end\n").expect("the end");
    assert!(
        guide().contains(example),
        "docs/modules.md needs this example:\n{example}"
    );
}

#[tokio::test]
async fn the_example_sends_one_mail_for_each_request() {
    let [acme, _] = two_workspaces();
    let project = ProjectId(CountedIds::nth(1));
    let delivery = FakeDelivery::default();
    let sender = delivery.add_sender(acme.id, project, "Acme");
    let contact = delivery.add_person(acme.id, project, &["ines@example.com"])[0];
    let sign_up = |request, at| SignUp {
        request: CountedIds::nth(request),
        project,
        sender: sender.id,
        contact,
        record: test_record(1),
        at,
    };
    let text = finished(PurposeKind::Service, "Please confirm your address.");
    let later = TEST_NOW + Duration::days(2);
    let requests = [
        (sign_up(10, TEST_NOW), 1),
        (sign_up(10, TEST_NOW), 1),
        (sign_up(11, later), 2),
        (sign_up(11, later), 2),
    ];
    for (request, mails) in requests {
        let transaction = FakeTransaction::begin();
        let call = call_in(&acme);
        let queued = ask_to_confirm(&delivery, &call, &transaction, &request, text.clone()).await;
        transaction.keep();
        assert_eq!(queued, Ok(Ok(())));
        delivery.work(request.at);
        let taken = delivery.taken();
        let to: Vec<&str> = taken.iter().map(|mail| mail.to.as_str()).collect();
        assert_eq!(to, vec!["ines@example.com"; mails]);
    }
}
