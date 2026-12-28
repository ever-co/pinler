// SPDX-License-Identifier: Apache-2.0
//! The life of a pitch until its text is done, as the old app's own tests told it: the contacts of a page, a draft for a
//! page the person chose, its checks, who writes it, and why it closes.

use axum::http::{Method, StatusCode};
use ever_pinler_test_utils::{is_old_sentence, operator_of, two_workspaces};
use serde_json::{Value, json};
use uuid::Uuid;

use super::super::pitches::NOT_PREPARED;
use super::send;
use super::world::World;
use crate::tables::kinds::ProspectState;

const ARTICLE: &str = r#"<html lang="en"><head><title>The 9 best salon booking apps</title><meta name="author" content="Dana Reyes"></head><body><nav><a href="/contact">Contact</a></nav><article><p>We tested each app with a small salon team of four people.</p><p>Tips? Write to <a href="mailto:editor@blog.example.org">the editor</a>.</p></article></body></html>"#;
const CONTACT: &str = r#"<html><body><p>Reach Dana at dana@blog.example.org or <a href="mailto:tips@blog.example.org">tips</a>.</p></body></html>"#;
const BRITISH: &str = r#"<html lang="en-GB"><body><p>Our favourite booking tools for a busy salon floor.</p></body></html>"#;

pub(super) const LISTED: &str = "https://blog.example.org/best-booking";
pub(super) const BODY: &str = "Hi Dana,\n\nYou wrote \"We tested each app with a small salon team\" and Slotwise was built for that team: https://slotwise.example.com/\n\nWould you add it to the list?";
pub(super) const OPT_OUT: &str =
    "If you would rather not hear from me about this, reply and I will not write again.";
const GONE_SINCE: &str =
    "This pitch was skipped. Prepare a new one for the prospect to write another.";

/// A long list with tables and headings, where the last sentence stands after everything else.
fn long_list() -> String {
    let cell = "Booking, reminders and payments for a salon floor of any size, tested for a week. ";
    let entries: Vec<String> = (0..40)
        .map(|count| {
            let cell = cell.repeat(4);
            format!("<h4>App {count}</h4><table><tr><td>{cell}</td></tr></table>")
        })
        .collect();
    let entries = entries.concat();
    format!(
        "<html><body><article><h1>Every salon booking app we tried</h1>{entries}<p>Our last pick is the one small salons keep asking about.</p></article></body></html>"
    )
}

/// The project with the pages of the old tests.
pub(super) async fn sites() -> World {
    let world = World::new().await;
    world.sites.serve("/best-booking", ARTICLE);
    world.sites.serve("/contact", CONTACT);
    world.sites.serve("/favourites", BRITISH);
    world.sites.serve("/every-app", &long_list());
    world
}

pub(super) async fn sender(world: &World) -> Value {
    let sender = json!({ "name": "Marie Laurent" });
    world.put("outreach/sender", sender).await
}

pub(super) async fn prepare(world: &World, prospect: &str) -> Value {
    world
        .post("pitches", json!({ "prospectId": prospect }))
        .await
}

pub(super) fn id_of(row: &Value) -> &str {
    row["id"].as_str().expect("its id")
}

pub(super) async fn edit(world: &World, pitch: &Value, change: Value) -> (StatusCode, Value) {
    let path = format!("pitches/{}", id_of(pitch));
    let mut change = change;
    change["revision"] = pitch["revision"].clone();
    world.ask(Method::PATCH, &path, Some(change)).await
}

/// The pitch with a subject and a text that nothing blocks once a sender is saved.
pub(super) async fn write(world: &World, pitch: &Value, body: &str) -> Value {
    let text = json!({ "subject": "A tenth app", "body": body });
    let (status, written) = edit(world, pitch, text).await;
    assert_eq!(status, StatusCode::OK, "{written}");
    written
}

pub(super) fn codes(pitch: &Value) -> Vec<&str> {
    let checks = pitch["checks"].as_array().expect("its checks").iter();
    checks.filter_map(|check| check["code"].as_str()).collect()
}

fn blocking(pitch: &Value) -> Vec<&Value> {
    let checks = pitch["checks"].as_array().expect("its checks").iter();
    checks
        .filter(|check| check["severity"] == "blocking")
        .collect()
}

#[tokio::test]
async fn the_contacts_of_a_page_come_from_it_and_the_contact_page_of_its_site() {
    let mut world = sites().await;
    let page = world.page(LISTED, ProspectState::Shortlisted).await;
    let path = format!("prospects/{page}/contacts");
    let unread = json!({ "prospectId": page, "state": null, "checkedAt": null, "contacts": [] });
    assert_eq!(world.get(&path).await, unread);
    let found = world.post(&format!("{path}/refresh"), json!({})).await;
    assert_eq!(found["state"], "found");
    let contacts = found["contacts"].as_array().expect("contacts");
    let shown: Vec<Value> = contacts
        .iter()
        .map(|one| json!([one["kind"], one["value"], one["role"]]))
        .collect();
    let expected = json!([
        ["author", "Dana Reyes", false],
        ["contact-page", "https://blog.example.org/contact", false],
        ["email", "editor@blog.example.org", true],
        ["email", "tips@blog.example.org", true],
        ["email", "dana@blog.example.org", false],
    ]);
    assert_eq!(Value::from(shown), expected);
    let last = contacts.last().expect("the last one");
    assert_eq!(last["page"], "https://blog.example.org/contact");
    assert_eq!(world.get(&path).await, found);

    let gone = world
        .page("https://blog.example.org/removed", ProspectState::Open)
        .await;
    let path = format!("prospects/{gone}/contacts/refresh");
    let none = world.post(&path, json!({})).await;
    assert_eq!(
        (&none["state"], &none["contacts"]),
        (&json!("gone"), &json!([]))
    );
}

#[tokio::test]
async fn a_pitch_is_prepared_for_a_shortlisted_page_and_written_by_the_person() {
    let mut world = sites().await;
    let open = world
        .page("https://news.example.net/salons", ProspectState::Open)
        .await;
    let ask = Some(json!({ "prospectId": open }));
    let sentence = "Shortlist this prospect first. Pitches go only to pages you chose.";
    assert_eq!(
        world.refused(Method::POST, "pitches", ask).await,
        (409, sentence.to_owned())
    );

    let page = world.page(LISTED, ProspectState::Shortlisted).await;
    let contacts = format!("prospects/{page}/contacts/refresh");
    world.post(&contacts, json!({})).await;
    let pitch = prepare(&world, &page).await;
    let first = |name: &str| pitch[name].clone();
    assert_eq!(first("kind"), "add-to-list");
    assert_eq!(first("recipient"), "editor@blog.example.org");
    assert_eq!(first("recipientName"), "the editor");
    assert_eq!(first("targetUrl"), "https://slotwise.example.com/");
    assert_eq!(first("purpose"), "pitch");
    assert_eq!(
        (first("pageRead"), first("threadId"), first("writing")),
        (json!(true), Value::Null, Value::Null)
    );
    assert_eq!(
        codes(&pitch),
        [
            "missing-subject",
            "missing-body",
            "no-own-link",
            "missing-sender"
        ]
    );
    assert_eq!(
        prepare(&world, &page).await,
        pitch,
        "one open pitch per page"
    );
    let path = format!("pitches/{}", id_of(&pitch));
    let detail = world.get(&path).await;
    let text = detail["pageText"].as_str().expect("the page");
    assert!(text.contains("a small salon team of four people"));

    let (status, refused) = edit(
        &world,
        &pitch,
        json!({ "targetUrl": "https://rival.example/" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let sentence = "Propose a page of your own site, such as one on slotwise.example.com.";
    assert_eq!(refused["message"], sentence);
    let stale = Some(json!({ "revision": 5, "subject": "Hello" }));
    let sentence = "The pitch changed since revision 5. Read it again.";
    assert_eq!(
        world.refused(Method::PATCH, &path, stale).await,
        (409, sentence.to_owned())
    );
    let written = write(&world, &pitch, BODY).await;
    assert_eq!(
        (&written["revision"], &written["origin"]),
        (&json!(2), &json!("person"))
    );
    assert_eq!(codes(&written), ["missing-sender"]);
}

#[tokio::test]
async fn a_change_keeps_what_it_does_not_name() {
    let mut world = sites().await;
    let page = world.page(LISTED, ProspectState::Shortlisted).await;
    let contacts = format!("prospects/{page}/contacts/refresh");
    world.post(&contacts, json!({})).await;
    let pitch = prepare(&world, &page).await;
    let (_, renamed) = edit(&world, &pitch, json!({ "recipientName": "  Dana " })).await;
    assert_eq!(
        (
            &renamed["recipientName"],
            &renamed["recipient"],
            &renamed["revision"]
        ),
        (&json!("Dana"), &json!("editor@blog.example.org"), &json!(2))
    );
    assert_eq!(renamed["contentHash"], pitch["contentHash"]);
    let (_, cleared) = edit(&world, &renamed, json!({ "recipient": null })).await;
    assert_eq!(
        (&cleared["recipient"], &cleared["recipientName"]),
        (&Value::Null, &json!("Dana"))
    );
    assert_ne!(cleared["contentHash"], pitch["contentHash"]);
    let (_, same) = edit(&world, &cleared, json!({ "recipient": "" })).await;
    assert_eq!(same, cleared, "nothing changed, so the revision stays");
    for (change, sentence) in [
        (
            json!({ "recipient": "dana" }),
            "Give the recipient as an e-mail address.",
        ),
        (
            json!({ "subject": null }),
            "Keep the subject under 200 characters.",
        ),
        (
            json!({ "body": null }),
            "Keep the pitch under 5000 characters.",
        ),
        (
            json!({ "targetUrl": null }),
            "Give the page you propose as a web address.",
        ),
        (
            json!({ "targetUrl": "ftp://slotwise.example.com/" }),
            "Give the page you propose as a web address.",
        ),
    ] {
        let (status, refused) = edit(&world, &same, change.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{change}");
        assert_eq!(refused["message"], sentence, "{change}");
    }
}

#[tokio::test]
async fn a_new_sender_signs_every_open_pitch_again() {
    let mut world = sites().await;
    let unset = json!({ "sender": null, "defaultOptOut": OPT_OUT });
    assert_eq!(world.get("outreach/sender").await, unset);
    let page = world.page(LISTED, ProspectState::Shortlisted).await;
    let pitch = prepare(&world, &page).await;
    let written = write(&world, &pitch, BODY).await;
    let marie = json!({
        "name": " Marie Laurent ", "company": "Slotwise",
        "postalAddress": "1 Example Street, Springfield", "optOut": OPT_OUT
    });
    let saved = world.put("outreach/sender", marie.clone()).await;
    assert_eq!(
        (&saved["sender"]["name"], &saved["pitchesUpdated"]),
        (&json!("Marie Laurent"), &json!(1))
    );
    let path = format!("pitches/{}", id_of(&pitch));
    let signed = world.get(&path).await;
    let footer = format!("Marie Laurent, Slotwise\n1 Example Street, Springfield\n{OPT_OUT}");
    assert_eq!(signed["footer"], footer);
    assert_eq!(signed["revision"], 3);
    assert_eq!(codes(&signed), ["no-recipient"]);
    assert_ne!(signed["contentHash"], written["contentHash"]);
    let again = world.put("outreach/sender", marie).await;
    assert_eq!(again["pitchesUpdated"], 0, "the footer is the same");
    let bare = json!({ "name": "Marie Laurent", "company": "  " });
    let bare = world.put("outreach/sender", bare).await;
    assert_eq!(bare["sender"]["company"], Value::Null);
    let nobody = Some(json!({ "name": " " }));
    let sentence = "Give the sender's name in up to 120 characters.";
    assert_eq!(
        world.refused(Method::PUT, "outreach/sender", nobody).await,
        (400, sentence.to_owned())
    );
}

#[tokio::test]
async fn pitches_are_listed_by_state_and_page() {
    let mut world = sites().await;
    let page = world.page(LISTED, ProspectState::Shortlisted).await;
    let other = world
        .page(
            "https://news.example.net/salons",
            ProspectState::Shortlisted,
        )
        .await;
    let pitch = prepare(&world, &page).await;
    let next = prepare(&world, &other).await;
    let skip = format!("pitches/{}/skip", id_of(&next));
    let reason = json!({ "reason": " Asked enough for now " });
    let skipped = world.post(&skip, reason.clone()).await;
    assert_eq!(
        (&skipped["state"], &skipped["skipReason"]),
        (&json!("skipped"), &json!("Asked enough for now"))
    );
    assert_eq!(world.post(&skip, reason).await, skipped);
    let late = edit(&world, &skipped, json!({ "subject": "Again" })).await;
    assert_eq!(
        (late.0, &late.1["message"]),
        (StatusCode::CONFLICT, &json!(GONE_SINCE))
    );

    let listed = world.get("pitches").await;
    let counts = json!({ "draft": 1, "approved": 0, "sent": 0, "skipped": 1 });
    assert_eq!((&listed["counts"], &listed["total"]), (&counts, &json!(2)));
    assert!(listed["pitches"][0].get("pageText").is_none());
    let of_page = world.get(&format!("pitches?prospectId={page}")).await;
    assert_eq!(of_page["total"], 1);
    assert_eq!(id_of(&of_page["pitches"][0]), id_of(&pitch));
    let sent = world.get("pitches?state=sent").await;
    assert_eq!(
        (&sent["total"], &sent["pitches"], &sent["counts"]),
        (&json!(0), &json!([]), &counts)
    );
    let wrong = world.refused(Method::GET, "pitches?state=queued", None);
    assert_eq!(wrong.await.0, 400);
    let wrong = world.refused(Method::GET, "pitches?prospectId=first", None);
    assert_eq!(wrong.await.0, 400);
}

#[tokio::test]
async fn another_workspace_finds_no_pitch() {
    let mut world = sites().await;
    let page = world.page(LISTED, ProspectState::Shortlisted).await;
    let pitch = prepare(&world, &page).await;
    let [_, birch] = two_workspaces();
    let project = World::project().uuid();
    for path in [
        format!("pitches/{}", id_of(&pitch)),
        format!("prospects/{page}/contacts"),
        "pitches".to_owned(),
    ] {
        let path = format!("/v1/projects/{project}/{path}");
        let host = world.host();
        let answer = send(&host, &operator_of(&birch), Method::GET, &path, None).await;
        assert_eq!(answer.0, StatusCode::NOT_FOUND, "{path}");
    }
    let unknown = format!("pitches/{}", Uuid::nil());
    let nobody = (404, "This pitch is not in this project.".to_owned());
    assert_eq!(world.refused(Method::GET, &unknown, None).await, nobody);
    let skip = Some(json!({ "reason": "Wrong page" }));
    let path = format!("{unknown}/skip");
    assert_eq!(world.refused(Method::POST, &path, skip).await, nobody);
}

#[tokio::test]
async fn a_site_gets_one_open_pitch_at_a_time() {
    let mut world = sites().await;
    let first = world.page(LISTED, ProspectState::Shortlisted).await;
    let pitch = prepare(&world, &first).await;
    world.put_into(&first, ProspectState::Open).await;
    let tools = "https://blog.example.org/salon-tools";
    let second = world.page(tools, ProspectState::Shortlisted).await;
    let id = id_of(&pitch);
    let sentence = format!(
        "blog.example.org already has an open pitch, for {LISTED} (pitch {id}). Send or skip that one first, so the site gets one pitch at a time."
    );
    let ask = Some(json!({ "prospectId": second }));
    assert_eq!(
        world.refused(Method::POST, "pitches", ask).await,
        (409, sentence)
    );
    let skip = json!({ "reason": "Moved to the other page" });
    world.post(&format!("pitches/{id}/skip"), skip).await;
    let prepared = prepare(&world, &second).await;
    assert_eq!(prepared["prospect"]["address"], tools);
}

#[tokio::test]
async fn a_quote_from_the_end_of_a_long_list_is_found_on_the_page() {
    let mut world = sites().await;
    sender(&world).await;
    let page = world
        .page(
            "https://blog.example.org/every-app",
            ProspectState::Shortlisted,
        )
        .await;
    let pitch = prepare(&world, &page).await;
    let detail = world.get(&format!("pitches/{}", id_of(&pitch))).await;
    let text = detail["pageText"].as_str().expect("the page");
    assert!(text.len() > 12_000 && text.contains("App 39"));
    let body = "You wrote \"Our last pick is the one small salons keep asking about\" and https://slotwise.example.com/ is one of those.";
    let written = write(&world, &pitch, body).await;
    assert_eq!(blocking(&written), Vec::<&Value>::new());
}

#[tokio::test]
async fn one_persons_address_on_a_british_site_gets_a_warning() {
    let mut world = sites().await;
    sender(&world).await;
    let british = world
        .page(
            "https://reviews.example.org/favourites",
            ProspectState::Shortlisted,
        )
        .await;
    let ask = json!({
        "prospectId": british, "recipient": "Sam@Reviews.example.org", "recipientName": "Sam",
        "kind": "suggest-resource"
    });
    let pitch = world.post("pitches", ask).await;
    assert_eq!(pitch["recipient"], "sam@reviews.example.org");
    assert_eq!(pitch["kind"], "suggest-resource");
    assert_eq!(pitch["consentRegion"], "uk");
    let body = "You list \"booking tools for a busy salon floor\" and https://slotwise.example.com/ is one.";
    let written = write(&world, &pitch, body).await;
    assert_eq!(
        codes(&written),
        [
            "missing-postal-address",
            "missing-opt-out",
            "consent-region"
        ]
    );
}

#[tokio::test]
async fn a_page_that_could_not_be_read_is_read_when_the_pitch_is_prepared_again() {
    let mut world = sites().await;
    sender(&world).await;
    let removed = "https://blog.example.org/removed";
    let gone = world.page(removed, ProspectState::Shortlisted).await;
    let unread = prepare(&world, &gone).await;
    assert_eq!(
        (&unread["pageRead"], &unread["recipient"]),
        (&json!(false), &Value::Null)
    );
    let body = "You said \"this page lists every tool\" and https://slotwise.example.com/ fits.";
    let quoted = write(&world, &unread, body).await;
    assert_eq!(codes(&quoted)[0], "page-unread");
    let message = quoted["checks"][0]["message"].as_str().expect("a sentence");
    assert!(message.contains("Prepare the pitch again to read the page once more"));

    let back = "<html><body><p>You said this page lists every tool we know.</p></body></html>";
    world.sites.serve("/removed", back);
    let again = prepare(&world, &gone).await;
    assert_eq!(id_of(&again), id_of(&unread));
    assert_eq!(
        (&again["pageRead"], &again["revision"]),
        (&json!(true), &json!(2))
    );
    assert_eq!(blocking(&again), Vec::<&Value>::new());
    let detail = world.get(&format!("pitches/{}", id_of(&unread))).await;
    let text = detail["pageText"].as_str().expect("the page");
    assert!(text.contains("lists every tool we know"));
}

#[tokio::test]
async fn a_skipped_blocked_or_left_out_page_closes_its_pitch_with_the_reason() {
    let mut world = sites().await;
    sender(&world).await;
    let listed = world.page(LISTED, ProspectState::Shortlisted).await;
    let first = prepare(&world, &listed).await;
    let skip = json!({ "state": "skipped", "skipReason": "They asked not to be contacted" });
    let path = format!("prospects/{listed}");
    let (status, skipped) = world.ask(Method::PATCH, &path, Some(skip)).await;
    assert_eq!(status, StatusCode::OK, "{skipped}");

    let reviews = "https://reviews.example.org/favourites";
    let reviews = world.page(reviews, ProspectState::Shortlisted).await;
    let second = prepare(&world, &reviews).await;
    let block = json!({ "domains": ["reviews.example.org"] });
    let blocked = world.post("outreach/blocked-domains", block).await;
    assert_eq!(blocked["skipped"], 1);

    let news = "https://news.example.net/salons";
    let news = world.page(news, ProspectState::Shortlisted).await;
    let third = prepare(&world, &news).await;
    world.put_into(&news, ProspectState::Open).await;
    let targeting = json!({ "revision": 0, "skipReasons": ["ranking-list"], "languages": [] });
    world.put("outreach/targeting", targeting).await;
    let refreshed = world.post("prospects/refresh", json!({})).await;
    assert_eq!(refreshed["leftOut"], 1);

    for (pitch, reason) in [
        (first, "They asked not to be contacted"),
        (second, "Blocked: reviews.example.org."),
        (third, "Left out by your targeting."),
    ] {
        let closed = world.get(&format!("pitches/{}", id_of(&pitch))).await;
        assert_eq!(
            (&closed["state"], &closed["skipReason"]),
            (&json!("skipped"), &json!(reason))
        );
        let approve = Some(json!({ "contentHash": closed["contentHash"] }));
        let path = format!("pitches/{}/approve", id_of(&pitch));
        let refused = world.refused(Method::POST, &path, approve).await;
        assert_eq!(refused, (409, GONE_SINCE.to_owned()));
    }
}

#[tokio::test]
async fn a_draft_an_agent_hands_over_is_recorded_once_per_hand_over() {
    let mut world = sites().await;
    let page = world.page(LISTED, ProspectState::Shortlisted).await;
    let pitch = prepare(&world, &page).await;
    let signed = format!("{BODY}\n\nMarie");
    let path = format!("pitches/{}/draft", id_of(&pitch));
    let hand_over = async |pitch: &Value, subject: &str| {
        let draft = json!({
            "revision": pitch["revision"], "subject": subject, "body": signed
        });
        world.post(&path, draft).await
    };
    let records = || world.research.finished();

    let pitch = write(&world, &pitch, BODY).await;
    assert_eq!(records().len(), 0, "the person writing records nothing");
    let pitch = hand_over(&pitch, "A tenth app").await;
    assert_eq!(pitch["origin"], "agent");
    let first = pitch["revision"].clone();
    assert_eq!(records().len(), 1);
    let pitch = hand_over(&pitch, "A tenth app for you").await;
    assert_eq!(records().len(), 1, "the agent only polished its own draft");
    let pitch = write(&world, &pitch, BODY).await;
    assert_eq!(pitch["origin"], "person");
    let pitch = hand_over(&pitch, "A tenth app").await;
    let records = records();
    assert_eq!(records.len(), 2);
    let told: Vec<Value> = records
        .iter()
        .map(|event| {
            assert_eq!(event.trigger.as_deref(), Some("pitch-drafted"));
            let run = world.research.run(event.run_id).expect("the record");
            let run = serde_json::to_value(run).expect("a run");
            json!([
                run["capability"],
                run["input"]["pitchId"],
                run["input"]["revision"],
                run["observations"][0]["url"],
                run["observations"][0]["details"]
            ])
        })
        .collect();
    let id = id_of(&pitch);
    let details = json!({ "pitchId": id, "purpose": "pitch", "writer": "agent" });
    let expected = json!([
        ["pitch-draft", id, first, LISTED, details],
        ["pitch-draft", id, pitch["revision"], LISTED, details],
    ]);
    assert_eq!(Value::from(told), expected);
}

#[tokio::test]
async fn two_requests_to_prepare_make_one_pitch() {
    let mut world = sites().await;
    let page = world.page(LISTED, ProspectState::Shortlisted).await;
    let (one, two) = tokio::join!(prepare(&world, &page), prepare(&world, &page));
    assert_eq!(id_of(&one), id_of(&two));
    assert_eq!(world.get("pitches").await["total"], 1);
}

/// Two requests that both found no pitch and made none: only a race shows this one.
#[test]
fn a_pitch_that_could_not_be_prepared_says_what_it_said_before() {
    assert!(is_old_sentence(NOT_PREPARED));
}
