// SPDX-License-Identifier: Apache-2.0
//! What `delivery` makes of the mails of a series.

use std::collections::BTreeMap;

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_automation_api::RunStep;
use ever_pinler_automation_api::testing::series::{self, Bench};
use ever_pinler_core::id::ContactId;
use ever_pinler_delivery_api::testing::{FakeDelivery, Letters};
use ever_pinler_delivery_api::{DeliverySend, NewMessage, QueueMessages};
use ever_pinler_subscribers_api::AudienceId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, call_in, two_workspaces};

use crate::FakeBench;
use crate::fault::Fault;

/// What a series of two mails asks `emails.send` to do for three people.
async fn steps() -> Vec<RunStep> {
    let bench = FakeBench::with(Fault::None);
    series::asking_the_step(&bench).await;
    let [acme, _] = two_workspaces();
    bench.asked(&acme).await
}

/// The mail of a step, as `emails.send` queues it.
fn mail(step: &RunStep, letters: &Letters) -> NewMessage {
    let text = step.settings["text"].as_str().expect("a text");
    NewMessage {
        key: format!("emails:{}", step.key),
        record: step.what_for.clone(),
        group: step.group,
        ..letters.message(PurposeKind::Marketing, text)
    }
}

/// How many of these mails `delivery` takes as new ones.
async fn taken(steps: &[RunStep]) -> usize {
    let [acme, _] = two_workspaces();
    let project = steps[0].project;
    let delivery = FakeDelivery::default();
    let sender = delivery.add_sender(acme.id, project, "Acme");
    let mut readers: BTreeMap<ContactId, ContactId> = BTreeMap::new();
    let mut messages = Vec::new();
    for step in steps {
        let address = format!("reader-{}@example.com", readers.len());
        let person = step.contact.expect("a person");
        let reader = readers
            .entry(person)
            .or_insert_with(|| delivery.add_person(acme.id, project, &[&address])[0]);
        let letters = Letters {
            project,
            sender: sender.id,
            sender_mark: sender.mark.clone(),
            audience: AudienceId(CountedIds::nth(0xA0_0001)),
            contact: *reader,
        };
        let message = mail(step, &letters);
        delivery.stand_by(&message.purpose);
        messages.push(message);
    }
    let transaction = FakeTransaction::begin();
    let asked = QueueMessages { messages };
    let queued = delivery.queue(&call_in(&acme), &transaction, asked).await;
    transaction.keep();
    let queued = queued.expect("an answer").expect("queued");
    queued.iter().filter(|one| !one.was_there).count()
}

#[tokio::test]
async fn delivery_takes_every_mail_of_a_series() {
    let steps = steps().await;
    assert_eq!((steps.len(), taken(&steps).await), (6, 6));
}

/// Why each mail of a series has a group of its own.
#[tokio::test]
async fn in_one_group_everybody_gets_the_first_mail_only() {
    let mut steps = steps().await;
    let group = steps[0].group;
    for step in &mut steps {
        step.group = group;
    }
    assert_eq!(taken(&steps).await, 3);
}
