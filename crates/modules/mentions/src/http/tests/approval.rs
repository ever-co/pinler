// SPDX-License-Identifier: Apache-2.0
//! A message goes out only as the exact text a person approved, by the hash of what they read. What they sent is
//! recorded once with its thread, whatever is sent twice.

use axum::http::{Method, StatusCode};
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ActiveModelTrait as _, ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _,
};
use serde_json::{Value, json};
use uuid::Uuid;

use super::pitches::{BODY, LISTED, OPT_OUT, edit, id_of, prepare, sender, sites, write};
use super::world::World;
use crate::domain::threads::kinds::{PitchPurpose, ThreadState};
use crate::tables::kinds::ProspectState;
use crate::tables::{pitch, settings, thread};

const CHANGED: &str =
    "The pitch changed since you read it. Read it again and approve what you read.";

fn at(pitch: &Value, step: &str) -> String {
    format!("pitches/{}/{step}", id_of(pitch))
}

fn version(pitch: &Value) -> Value {
    json!({ "contentHash": pitch["contentHash"] })
}

fn by_mail(pitch: &Value) -> Value {
    json!({ "contentHash": pitch["contentHash"], "via": "mail-app" })
}

async fn approve(world: &World, pitch: &Value) -> Value {
    world.post(&at(pitch, "approve"), version(pitch)).await
}

/// A pitch to this page with a text that nothing blocks.
async fn written(world: &mut World, address: &str) -> (String, Value) {
    let page = world.page(address, ProspectState::Shortlisted).await;
    let pitch = prepare(world, &page).await;
    let plain = "Hi,\n\nSlotwise was built for small salon teams: https://slotwise.example.com/\n\nWould you add it?";
    let pitch = write(world, &pitch, plain).await;
    (page, pitch)
}

async fn block(world: &World, sites: &[&str]) {
    let sites = sites.iter().map(ToString::to_string).collect();
    let row = settings::ActiveModel {
        project_id: Set(World::project().uuid()),
        blocked_sites: Set(sites),
        ..Default::default()
    };
    let txn = world.txn().await;
    let own = settings::Column::WorkspaceId.eq(txn.scope().workspace().uuid());
    let change = settings::Entity::update(row).validate().expect("its key");
    let changed = change.filter(own).exec(txn.conn()).await;
    changed.expect("the settings");
    txn.commit().await.expect("they stay");
}

async fn threads(world: &World) -> Vec<thread::Model> {
    let txn = world.txn().await;
    let threads = thread::Entity::find()
        .filter(thread::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .order_by_asc(thread::Column::CreatedAt);
    threads.all(txn.conn()).await.expect("the threads")
}

#[tokio::test]
async fn a_person_approves_one_exact_text_and_sends_that_text() {
    let mut world = sites().await;
    let page = world.page(LISTED, ProspectState::Shortlisted).await;
    let contacts = format!("prospects/{page}/contacts/refresh");
    world.post(&contacts, json!({})).await;
    let pitch = prepare(&world, &page).await;
    let text = json!({ "subject": "A tenth app for your list", "body": BODY });
    let (_, unsigned) = edit(&world, &pitch, text).await;
    let path = at(&pitch, "approve");
    let refused = world.refused(Method::POST, &path, Some(version(&unsigned)));
    let (status, sentence) = refused.await;
    assert_eq!(status, 409);
    assert!(sentence.starts_with("Fix these first: Say who the pitch is from"));

    let marie = json!({
        "name": "Marie Laurent", "company": "Slotwise",
        "postalAddress": "1 Example Street, Springfield", "optOut": OPT_OUT
    });
    world.put("outreach/sender", marie).await;
    let signed = world.get(&format!("pitches/{}", id_of(&pitch))).await;
    let old = Some(version(&unsigned));
    assert_eq!(
        world
            .refused(Method::POST, &at(&pitch, "approve"), old)
            .await,
        (409, CHANGED.to_owned())
    );
    let path = at(&pitch, "handoff");
    let early = world.refused(Method::GET, &path, None);
    let sentence = "Approve the pitch first. The hand-off gives only approved text.";
    assert_eq!(early.await, (409, sentence.to_owned()));

    let approved = approve(&world, &signed).await;
    assert_eq!(
        (&approved["state"], &approved["approved"]),
        (&json!("approved"), &json!(true))
    );
    assert_eq!(
        approve(&world, &signed).await,
        approved,
        "a second yes changes nothing"
    );
    let handoff = world.get(&at(&pitch, "handoff")).await;
    let footer = signed["footer"].as_str().expect("the footer");
    assert_eq!(handoff["text"], format!("{BODY}\n\n{footer}"));
    assert_eq!(handoff["to"], "editor@blog.example.org");
    let mailto = handoff["mailto"].as_str().expect("the mail app");
    assert!(mailto.starts_with("mailto:editor@blog.example.org?subject=A%20tenth%20app"));

    let longer = json!({ "body": format!("{BODY} Thanks.") });
    let (_, edited) = edit(&world, &approved, longer).await;
    assert_eq!(
        (&edited["state"], &edited["approved"], &edited["approvedAt"]),
        (&json!("draft"), &json!(false), &Value::Null),
        "a changed text needs a new yes"
    );
    let path = at(&pitch, "sent");
    let refused = world.refused(Method::POST, &path, Some(by_mail(&edited)));
    let sentence = "Approve the pitch before you record it as sent.";
    assert_eq!(refused.await, (409, sentence.to_owned()));
    approve(&world, &edited).await;
    let nameless = Some(json!({ "via": "mail-app" }));
    let refused = world.refused(Method::POST, &path, nameless);
    assert_eq!(refused.await.0, 400);
    let earlier = world.refused(Method::POST, &path, Some(by_mail(&handoff)));
    let sentence = "The approved text is not the version you name. Read the hand-off again and record only the text you sent.";
    assert_eq!(earlier.await, (409, sentence.to_owned()));
}

#[tokio::test]
async fn a_changed_recipient_needs_a_new_approval() {
    let mut world = sites().await;
    sender(&world).await;
    let (_, pitch) = written(&mut world, LISTED).await;
    let approved = approve(&world, &pitch).await;
    let other = json!({ "recipient": "dana@blog.example.org" });
    let (_, readdressed) = edit(&world, &approved, other).await;
    assert_eq!(
        (&readdressed["state"], &readdressed["approved"]),
        (&json!("draft"), &json!(false))
    );
    let path = at(&pitch, "approve");
    let old = world.refused(Method::POST, &path, Some(version(&pitch)));
    assert_eq!(old.await, (409, CHANGED.to_owned()));
}

#[tokio::test]
async fn a_sent_pitch_opens_one_thread_and_takes_no_change() {
    let mut world = sites().await;
    sender(&world).await;
    let (page, pitch) = written(&mut world, LISTED).await;
    approve(&world, &pitch).await;
    let mut record = by_mail(&pitch);
    record["note"] = json!(" From my work address ");
    let sent = world.post(&at(&pitch, "sent"), record).await;
    assert_eq!(
        (&sent["state"], &sent["sentVia"], &sent["sentNote"]),
        (
            &json!("sent"),
            &json!("mail-app"),
            &json!("From my work address")
        )
    );
    assert!(sent["sentAt"].is_string());
    let [thread] = &threads(&world).await[..] else {
        panic!("one thread");
    };
    assert_eq!(sent["threadId"], thread.id.to_string());
    assert_eq!(
        (thread.state, thread.follow_ups_sent, thread.revision),
        (ThreadState::Sent, 0, 1)
    );
    assert!(thread.last_outgoing_at.is_some());

    let again = json!({ "contentHash": pitch["contentHash"], "via": "copy" });
    assert_eq!(world.post(&at(&pitch, "sent"), again).await, sent);
    let other = json!({ "contentHash": "f".repeat(64), "via": "copy" });
    let path = at(&pitch, "sent");
    let refused = world.refused(Method::POST, &path, Some(other));
    let sentence = "This pitch was already recorded as sent, with another version of the text.";
    assert_eq!(refused.await, (409, sentence.to_owned()));
    let (status, late) = edit(&world, &sent, json!({ "subject": "Again" })).await;
    let closed = "This pitch was sent. Prepare a new one for the prospect to write another.";
    assert_eq!(
        (status, &late["message"]),
        (StatusCode::CONFLICT, &json!(closed))
    );
    let ask = Some(json!({ "prospectId": page }));
    let (status, sentence) = world.refused(Method::POST, "pitches", ask).await;
    assert_eq!(status, 409);
    assert!(sentence.contains("already has a thread"), "{sentence}");
    assert_eq!(threads(&world).await.len(), 1);
    let handoff = world.get(&at(&pitch, "handoff")).await;
    assert_eq!(
        handoff["state"], "sent",
        "the text that went out stays readable"
    );
}

#[tokio::test]
async fn two_records_of_one_message_count_it_once() {
    let mut world = sites().await;
    sender(&world).await;
    let (_, pitch) = written(&mut world, LISTED).await;
    approve(&world, &pitch).await;
    let path = at(&pitch, "sent");
    let record = || world.post(&path, by_mail(&pitch));
    let (one, two) = tokio::join!(record(), record());
    assert_eq!(one, two);
    assert_eq!(threads(&world).await.len(), 1);
}

#[tokio::test]
async fn a_follow_up_counts_once_in_its_thread() {
    let mut world = sites().await;
    sender(&world).await;
    let (_, first) = written(&mut world, LISTED).await;
    approve(&world, &first).await;
    let sent = world.post(&at(&first, "sent"), by_mail(&first)).await;
    let thread: Uuid = sent["threadId"]
        .as_str()
        .expect("a thread")
        .parse()
        .expect("its id");

    // What the steps of a thread will prepare: another open message of the same prospect that names its thread.
    let txn = world.txn().await;
    let id: Uuid = id_of(&first).parse().expect("its id");
    let own = pitch::Column::WorkspaceId.eq(txn.scope().workspace().uuid());
    let row = pitch::Entity::find_by_id(id)
        .filter(own)
        .one(txn.conn())
        .await;
    let row = row.expect("the pitches").expect("the first one");
    let follow_up = Uuid::from_u128(row.id.as_u128() + 1);
    let copy = pitch::ActiveModel {
        id: Set(follow_up),
        thread_id: Set(Some(thread)),
        purpose: Set(PitchPurpose::FollowUp),
        state: Set(crate::domain::pitches::kinds::PitchState::Draft),
        approved_hash: Set(None),
        approved_at: Set(None),
        sent_at: Set(None),
        sent_via: Set(None),
        ..row.into()
    };
    let added = pitch::Entity::insert(copy.reset_all())
        .exec(txn.conn())
        .await;
    added.expect("the follow-up");
    txn.commit().await.expect("it stays");

    let follow_up = world.get(&format!("pitches/{follow_up}")).await;
    approve(&world, &follow_up).await;
    let path = at(&follow_up, "sent");
    let record = || world.post(&path, by_mail(&follow_up));
    let (one, two) = tokio::join!(record(), record());
    assert_eq!(one, two);
    world.post(&path, by_mail(&follow_up)).await;
    let [thread] = &threads(&world).await[..] else {
        panic!("still one thread");
    };
    assert_eq!((thread.follow_ups_sent, thread.revision), (1, 2));
}

#[tokio::test]
async fn a_page_off_the_shortlist_or_a_blocked_site_gets_nothing() {
    let mut world = sites().await;
    sender(&world).await;
    let (page, pitch) = written(&mut world, LISTED).await;
    approve(&world, &pitch).await;
    let steps = || {
        [
            (Method::GET, at(&pitch, "handoff"), None),
            (Method::POST, at(&pitch, "approve"), Some(version(&pitch))),
            (Method::POST, at(&pitch, "sent"), Some(by_mail(&pitch))),
        ]
    };
    let path = format!("prospects/{page}");
    let open = Some(json!({ "state": "open" }));
    let (status, reopened) = world.ask(Method::PATCH, &path, open.clone()).await;
    assert_eq!(status, StatusCode::OK, "{reopened}");
    let unlisted = "This prospect is no longer shortlisted. Shortlist it again under Prospects, or skip this pitch.";
    for (method, path, body) in steps() {
        let refused = world.refused(method, &path, body).await;
        assert_eq!(refused, (409, unlisted.to_owned()), "{path}");
    }
    world.put_into(&page, ProspectState::Shortlisted).await;
    block(&world, &["example.org"]).await;
    let blocked =
        "You blocked example.org. Unblock it under Blocked sites first, or skip this pitch.";
    for (method, path, body) in steps() {
        let refused = world.refused(method, &path, body).await;
        assert_eq!(refused, (409, blocked.to_owned()), "{path}");
    }
    block(&world, &[]).await;
    world.get(&at(&pitch, "handoff")).await;
    world.post(&at(&pitch, "sent"), by_mail(&pitch)).await;
    world.ask(Method::PATCH, &path, open).await;
    world.get(&at(&pitch, "handoff")).await;
}

#[tokio::test]
async fn several_pitches_are_approved_each_by_the_version_read() {
    let mut world = sites().await;
    sender(&world).await;
    let (_, first) = written(&mut world, LISTED).await;
    let (_, second) = written(&mut world, "https://reviews.example.net/best-booking").await;
    let entry =
        |pitch: &Value, hash: &Value| json!({ "pitchId": pitch["id"], "contentHash": hash });
    let asked = json!({ "pitches": [
        entry(&first, &first["contentHash"]),
        entry(&second, &json!("f".repeat(64))),
        { "pitchId": "first", "contentHash": first["contentHash"] },
    ] });
    let done = world.post("pitches/approve", asked).await;
    let approved = done["approved"].as_array().expect("the approved");
    assert_eq!(approved.len(), 1);
    assert_eq!(
        (id_of(&approved[0]), &approved[0]["state"]),
        (id_of(&first), &json!("approved"))
    );
    let skipped = json!([
        { "index": 1, "pitchId": second["id"], "reason": CHANGED },
        { "index": 2, "pitchId": null, "reason": "Give the id of a pitch." },
    ]);
    assert_eq!(done["skipped"], skipped);
    assert_eq!(done["summary"], json!({ "approved": 1, "skipped": 2 }));
    let untouched = world.get(&format!("pitches/{}", id_of(&second))).await;
    assert_eq!(untouched["approved"], false);

    let both = json!({ "pitches": [
        entry(&first, &first["contentHash"]), entry(&second, &second["contentHash"]),
    ] });
    let again = world.post("pitches/approve", both).await;
    assert_eq!(again["summary"], json!({ "approved": 2, "skipped": 0 }));
    let none = Some(json!({ "pitches": [] }));
    assert_eq!(
        world.refused(Method::POST, "pitches/approve", none).await.0,
        400
    );
}

#[tokio::test]
async fn the_checks_run_again_when_a_person_approves() {
    let mut world = sites().await;
    sender(&world).await;
    let (_, pitch) = written(&mut world, LISTED).await;
    let mut found = pitch["checks"].as_array().expect("its checks").iter();
    assert!(found.all(|check| check["severity"] == "warning"), "{pitch}");
    // The sender went away since, as an older row could have it.
    let row = settings::ActiveModel {
        project_id: Set(World::project().uuid()),
        sender: Set(None),
        ..Default::default()
    };
    let txn = world.txn().await;
    let own = settings::Column::WorkspaceId.eq(txn.scope().workspace().uuid());
    let change = settings::Entity::update(row).validate().expect("its key");
    let changed = change.filter(own).exec(txn.conn()).await;
    changed.expect("the settings");
    txn.commit().await.expect("they stay");
    let path = at(&pitch, "approve");
    let refused = world.refused(Method::POST, &path, Some(version(&pitch)));
    let (status, sentence) = refused.await;
    assert_eq!(status, 409);
    assert!(sentence.starts_with("Fix these first: "), "{sentence}");
    let kept = world.get(&format!("pitches/{}", id_of(&pitch))).await;
    assert_eq!(kept["state"], "draft");
    let codes = kept["checks"].as_array().expect("its checks").iter();
    assert!(
        codes
            .into_iter()
            .any(|check| check["code"] == "missing-sender")
    );
}
