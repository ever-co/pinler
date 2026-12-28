// SPDX-License-Identifier: Apache-2.0
//! What follows a sent pitch, as the old app's own tests told it: replies and what they ask for, follow-ups when they are
//! due, answers, another address, and the report.

use axum::http::{Method, StatusCode};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;
use time::format_description::well_known::Rfc3339;

use super::pitches::{BODY, LISTED, OPT_OUT, codes, edit, id_of, prepare, sites};
use super::send;
use super::world::World;
use crate::tables::kinds::ProspectState;

pub(super) const NEEDS_YOU: &str =
    "This reply asks for something only you can decide. Answer it yourself from your mail app.";
const WAITING: &str = "This prospect already has a thread waiting for an answer. Prepare a follow-up in it once one is due.";
const PRICED: &str = "Thanks! We charge 80 euros for a do-follow link.";
const NO_THREAD: &str = "This thread is not in this project.";

/// A pitch that went out, with its page and the address of its thread.
pub(super) struct Opened {
    pub(super) page: String,
    pub(super) sent: Value,
    pub(super) thread: String,
}

/// Writes, approves and records a message as sent, the way a person does.
pub(super) async fn send_out(world: &World, pitch: &Value, body: &str) -> Value {
    let mut text = json!({ "body": body });
    if pitch["subject"] == "" {
        text["subject"] = json!("A tenth app for your list");
    }
    let (status, written) = edit(world, pitch, text).await;
    assert_eq!(status, StatusCode::OK, "{written}");
    let path = format!("pitches/{}", id_of(pitch));
    let version = json!({ "contentHash": written["contentHash"] });
    world.post(&format!("{path}/approve"), version).await;
    let record = json!({ "contentHash": written["contentHash"], "via": "mail-app" });
    world.post(&format!("{path}/sent"), record).await
}

/// A pitch to the editor of this page, sent.
pub(super) async fn opened(world: &mut World, address: &str) -> Opened {
    let page = world.page(address, ProspectState::Shortlisted).await;
    let ask = json!({
        "prospectId": page, "recipient": "editor@blog.example.org", "recipientName": "Dana"
    });
    let pitch = world.post("pitches", ask).await;
    let sent = send_out(world, &pitch, BODY).await;
    let thread = sent["threadId"].as_str().expect("its thread");
    let thread = format!("outreach/{thread}");
    Opened { page, sent, thread }
}

/// The project with a sender and the pages of the old tests.
pub(super) async fn ready() -> World {
    let world = sites().await;
    full_sender(&world).await;
    world
}

/// Saves a sender whose footer misses nothing.
pub(super) async fn full_sender(world: &World) {
    let marie = json!({
        "name": "Marie Laurent", "company": "Slotwise",
        "postalAddress": "1 Example Street, Springfield", "optOut": OPT_OUT
    });
    world.put("outreach/sender", marie).await;
}

/// Changes a thread, naming the revision it has now.
pub(super) async fn change(world: &World, thread: &str, change: Value) -> Value {
    let mut change = change;
    change["revision"] = world.get(thread).await["revision"].clone();
    let (status, changed) = world.ask(Method::PATCH, thread, Some(change)).await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    changed
}

pub(super) async fn paste(world: &World, thread: &str, reply: Value) -> Value {
    let path = format!("{thread}/replies");
    let (status, answer) = world.ask(Method::POST, &path, Some(reply)).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    answer
}

/// Asks for a step of a thread that takes no body.
async fn step(world: &World, thread: &str, step: &str) -> Value {
    world.post(&format!("{thread}/{step}"), json!({})).await
}

async fn refuses(world: &World, thread: &str, step: &str) -> (u16, String) {
    let path = format!("{thread}/{step}");
    world.refused(Method::POST, &path, None).await
}

/// The status another workspace gets.
async fn elsewhere(world: &World, method: Method, path: &str) -> StatusCode {
    let [_, birch] = two_workspaces();
    let path = format!("/v1/projects/{}/{path}", World::project().uuid());
    send(&world.host(), &operator_of(&birch), method, &path, None)
        .await
        .0
}

#[tokio::test]
async fn a_sent_pitch_opens_a_thread_and_a_reply_asking_for_money_waits_for_the_person() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let (sent, thread) = (&one.sent, one.thread.as_str());
    let listed = world.get("outreach").await;
    assert_eq!(listed["total"], 1);
    let counts = json!({
        "sent": 1, "replied": 0, "needs-you": 0, "agreed": 0, "live": 0, "removed": 0,
        "declined": 0, "no-answer": 0, "redirected": 0
    });
    assert_eq!(listed["counts"], counts);
    assert_eq!(listed["followUpsDue"], 0);
    assert_eq!(listed["followUpSettings"], json!({ "days": 5, "limit": 2 }));
    let summary = &listed["threads"][0];
    let told = json!([
        summary["id"],
        summary["state"],
        summary["subject"],
        summary["recipient"],
        summary["openingPitchId"],
        summary["followUpDue"]
    ]);
    let expected = json!([
        sent["threadId"],
        "sent",
        "A tenth app for your list",
        "editor@blog.example.org",
        sent["id"],
        false
    ]);
    assert_eq!(told, expected);
    let due = (world.now + Duration::days(5)).format(&Rfc3339);
    let due = due.expect("a moment");
    let shown = summary["followUpDueAt"].as_str().expect("when it is due");
    assert_eq!(shown.replace(".000Z", "Z"), due);
    assert_eq!(summary.get("replies"), None);

    let again = Some(json!({ "prospectId": one.page }));
    let refused = world.refused(Method::POST, "pitches", again).await;
    assert_eq!(refused, (409, WAITING.to_owned()));
    for path in [thread, "outreach", "outreach/report"] {
        let status = elsewhere(&world, Method::GET, path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    let shown = world.get(thread).await;
    assert_eq!(shown["messages"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        (
            &shown["messages"][0]["id"],
            &shown["messages"][0]["purpose"]
        ),
        (&sent["id"], &json!("pitch"))
    );
    assert_eq!(shown["replies"], json!([]));

    let priced = paste(&world, thread, json!({ "text": PRICED })).await;
    assert_eq!(priced["state"], "needs-you");
    let reasons = priced["reasons"].as_array().expect("the reasons");
    let reasons: Vec<Value> = reasons
        .iter()
        .map(|reason| json!([reason["kind"], reason["found"]]))
        .collect();
    assert_eq!(Value::from(reasons), json!([["price", "80 euros"]]));
    let reply = &priced["replies"][0];
    assert_eq!(
        (&reply["origin"], &reply["text"]),
        (&json!("person"), &json!(PRICED))
    );
    assert_eq!(priced["lastIncomingAt"], reply["receivedAt"]);
    for next in ["reply-draft", "follow-up"] {
        let refused = refuses(&world, thread, next).await;
        assert_eq!(refused, (409, NEEDS_YOU.to_owned()), "{next}");
    }

    let path = format!("{thread}/replies/{}", id_of(reply));
    let status = elsewhere(&world, Method::DELETE, &path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let agreed = change(&world, thread, json!({ "state": "agreed" })).await;
    assert_eq!(agreed["state"], "agreed");
    let (status, removed) = world.ask(Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    assert_eq!(
        json!([
            removed["replies"],
            removed["reasons"],
            removed["lastIncomingAt"]
        ]),
        json!([[], [], null])
    );
    assert_eq!(removed["state"], "agreed");
    let gone = "This reply is not in this thread.";
    assert_eq!(
        world.refused(Method::DELETE, &path, None).await,
        (404, gone.to_owned())
    );
}

#[tokio::test]
async fn the_person_changes_a_thread_naming_the_revision_they_read() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let thread = one.thread.as_str();
    let first = world.get(thread).await["revision"].as_i64().expect("one");
    let patch = |change: Value| world.ask(Method::PATCH, thread, Some(change));
    let agreed = json!({ "revision": first, "state": "agreed", "note": " Paying is not for us " });
    let (status, agreed) = patch(agreed).await;
    assert_eq!(status, StatusCode::OK, "{agreed}");
    assert_eq!(
        json!([
            agreed["state"],
            agreed["note"],
            agreed["revision"],
            agreed["placementUrl"]
        ]),
        json!(["agreed", "Paying is not for us", first + 1, null])
    );
    let (status, stale) = patch(json!({ "revision": first, "state": "live" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let sentence = format!("The thread changed since revision {first}. Read it again.");
    assert_eq!(stale["message"], sentence);
    let same = json!({ "revision": first + 1, "state": "agreed", "note": "Paying is not for us" });
    let (_, same) = patch(same).await;
    assert_eq!(
        same, agreed,
        "a change that changes nothing is no new revision"
    );

    let placement = "https://reviews.example.org/salon-guides/best-booking-apps";
    let placed = json!({ "revision": first + 1, "placementUrl": format!(" {placement} ") });
    let (status, placed) = patch(placed).await;
    assert_eq!(status, StatusCode::OK, "{placed}");
    assert_eq!(
        json!([
            placed["placementUrl"],
            placed["note"],
            placed["state"],
            placed["revision"]
        ]),
        json!([placement, "Paying is not for us", "agreed", first + 2])
    );
    let without = json!({ "revision": first + 2, "placementUrl": null, "note": " " });
    let (_, without) = patch(without).await;
    assert_eq!(
        json!([
            without["placementUrl"],
            without["note"],
            without["revision"]
        ]),
        json!([null, null, first + 3])
    );
    let by_hand = change(&world, thread, json!({ "state": "live" })).await;
    assert_eq!(by_hand["state"], "live");
}

#[tokio::test]
async fn every_state_is_set_by_hand_but_one() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let thread = one.thread.as_str();
    for state in [
        "replied",
        "needs-you",
        "agreed",
        "live",
        "removed",
        "declined",
        "no-answer",
        "sent",
    ] {
        let changed = change(&world, thread, json!({ "state": state })).await;
        assert_eq!(changed["state"], state);
        let listed = world.get(&format!("outreach?state={state}")).await;
        assert_eq!(
            (&listed["total"], &listed["counts"][state]),
            (&json!(1), &json!(1))
        );
    }
    let said = "Give state as sent, replied, needs-you, agreed, live, removed, declined or no-answer. To write to another address, redirect the thread.";
    let page = "Give the page that carries the mention as a web address.";
    let too_long = "n".repeat(301);
    for (change, sentence) in [
        (json!({ "state": "redirected" }), said),
        (json!({ "state": "waiting" }), said),
        (json!({ "state": null }), said),
        (
            json!({ "note": too_long }),
            "Keep the note under 300 characters.",
        ),
        (json!({ "placementUrl": "not a page" }), page),
        (json!({ "placementUrl": "ftp://blog.example.org/" }), page),
    ] {
        let mut change = change;
        change["revision"] = json!(1);
        let refused = world.refused(Method::PATCH, thread, Some(change.clone()));
        assert_eq!(refused.await, (400, sentence.to_owned()), "{change}");
    }
}

#[tokio::test]
async fn a_wrong_filter_is_refused_before_the_project_is_looked_for() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let said = "Give state as sent, replied, needs-you, agreed, live, removed, declined, no-answer or redirected.";
    let refused = world.refused(Method::GET, "outreach?state=waiting", None);
    assert_eq!(refused.await, (400, said.to_owned()));
    let other = World::project().uuid().to_string().replace('1', "7");
    let path = format!("/v1/projects/{other}/outreach?state=waiting");
    let (status, _) = send(&world.host(), &World::owner(), Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let nobody = "00000000-0000-0000-0000-000000000000";
    let listed = world.get(&format!("outreach?prospectId={nobody}")).await;
    assert_eq!(
        (&listed["total"], &listed["threads"]),
        (&json!(0), &json!([]))
    );
    let listed = world
        .get(&format!("outreach?prospectId={}", one.page))
        .await;
    assert_eq!(listed["total"], 1);
    let path = format!("outreach/{nobody}");
    let refused = world.refused(Method::GET, &path, None);
    assert_eq!(refused.await, (404, NO_THREAD.to_owned()));
}

#[tokio::test]
async fn a_reply_says_when_it_came_and_nothing_comes_from_the_future() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let path = format!("{}/replies", one.thread);
    let text = "Paste the reply, in up to 20,000 characters.";
    let when = "Give when the reply arrived as a date and time.";
    let later = "Give when the reply arrived, which cannot be later than now.";
    let too_long = "r".repeat(20_001);
    for (reply, sentence) in [
        (json!({ "text": " " }), text),
        (json!({ "text": too_long }), text),
        (json!({ "text": "Hello", "receivedAt": "yesterday" }), when),
        (json!({ "text": "Hello", "receivedAt": 5 }), when),
        (
            json!({ "text": "Hello", "receivedAt": "2999-01-01T00:00:00Z" }),
            later,
        ),
    ] {
        let refused = world.refused(Method::POST, &path, Some(reply)).await;
        assert_eq!(refused, (400, sentence.to_owned()));
    }
    let minutes = |minutes: i64| {
        let at = world.now + Duration::minutes(minutes);
        at.format(&Rfc3339).expect("a moment")
    };
    let soon = json!({ "text": "Hello", "receivedAt": minutes(4) });
    paste(&world, &one.thread, soon).await;
    let too_soon = Some(json!({ "text": "Hello", "receivedAt": minutes(6) }));
    let refused = world.refused(Method::POST, &path, too_soon).await;
    assert_eq!(refused, (400, later.to_owned()));
    let day = json!({ "text": "Hello", "receivedAt": "2020-01-02" });
    let kept = paste(&world, &one.thread, day).await;
    let first = kept["replies"][0]["receivedAt"].as_str().expect("a moment");
    assert!(first.starts_with("2020-01-02T00:00:00"), "{first}");
    let long = json!({ "text": "ä".repeat(20_000) });
    paste(&world, &one.thread, long).await;
}

/// An agent reads "half past nine" in a letter without knowing where it was written.
#[tokio::test]
async fn a_tool_says_the_time_zone_of_a_reply() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let path = format!("{}/replies", one.thread);
    let sentence = "Give when the reply arrived as a date and time with its time zone, such as 2026-12-20T09:30:00Z.";
    for unclear in ["2020-01-02T09:30:00", "2020-01-02"] {
        let reply = json!({ "text": "Hello", "receivedAt": unclear });
        let (status, answer) = world.ask_as_agent(Method::POST, &path, reply).await;
        let told = (status, answer["message"].as_str());
        assert_eq!(told, (StatusCode::BAD_REQUEST, Some(sentence)), "{unclear}");
    }
    let reply = json!({ "text": "Hello", "receivedAt": "2020-01-02T09:30:00+01:00" });
    let (status, kept) = world.ask_as_agent(Method::POST, &path, reply).await;
    assert_eq!(status, StatusCode::CREATED, "{kept}");
    let at = kept["replies"][0]["receivedAt"].as_str().expect("a moment");
    assert!(at.starts_with("2020-01-02T08:30:00"), "{at}");
}

#[tokio::test]
async fn only_a_reply_an_agent_recorded_that_waits_for_the_person_is_told() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let thread = one.thread.as_str();
    world.now += Duration::hours(2);
    let earlier = (world.now - Duration::hours(1)).format(&Rfc3339);
    let earlier = earlier.expect("a moment");
    let told = || world.research.finished().len();
    let pasted = paste(&world, thread, json!({ "text": PRICED })).await;
    assert_eq!((pasted["state"].as_str(), told()), (Some("needs-you"), 0));
    let ordinary = "Thanks, we will look at it next week.";
    let ordinary = json!({ "text": ordinary, "origin": "agent" });
    let ordinary = paste(&world, thread, ordinary).await;
    assert_eq!((ordinary["state"].as_str(), told()), (Some("replied"), 0));
    let late = json!({ "text": PRICED, "origin": "agent", "receivedAt": earlier });
    let late = paste(&world, thread, late).await;
    assert_eq!(
        (late["state"].as_str(), told()),
        (Some("replied"), 0),
        "a reply older than the last message keeps the thread as it was"
    );

    world.now += Duration::minutes(1);
    let recorded = json!({ "text": PRICED, "origin": "agent" });
    let recorded = paste(&world, thread, recorded).await;
    assert_eq!(recorded["state"], "needs-you");
    let events = world.research.finished();
    let [event] = &events[..] else {
        panic!("one record: {events:?}");
    };
    assert_eq!(event.trigger.as_deref(), Some("outreach-needs-you"));
    let run = world.research.run(event.run_id).expect("the record");
    let run = serde_json::to_value(run).expect("a run");
    let replies = recorded["replies"].as_array().expect("the replies");
    let reply = replies.last().expect("the latest one");
    let id = &one.sent["threadId"];
    assert_eq!(run["status"], "completed");
    assert_eq!(run["capability"], "outreach-reply");
    assert_eq!(
        run["input"],
        json!({ "threadId": id, "replyId": reply["id"] })
    );
    let seen = &run["observations"][0];
    assert_eq!(
        json!([seen["value"], seen["url"], seen["details"]]),
        json!(["needs-you", LISTED, { "threadId": id, "requests": ["price"] }])
    );
    assert!(!run.to_string().contains("80 euros"), "{run}");
}

#[tokio::test]
async fn two_replies_at_once_leave_the_thread_where_the_later_one_puts_it() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let thread = one.thread.as_str();
    for round in 0..10 {
        world.now += Duration::hours(1);
        let earlier = (world.now - Duration::minutes(1)).format(&Rfc3339);
        let priced = json!({ "text": PRICED, "receivedAt": earlier.expect("a moment") });
        let ordinary = json!({ "text": "Thanks, we will add it this week." });
        let ((), ()) = tokio::join!(async { drop(paste(&world, thread, priced).await) }, async {
            drop(paste(&world, thread, ordinary).await);
        },);
        let shown = world.get(thread).await;
        assert_eq!(shown["state"], "replied", "round {round}: {shown}");
        assert_eq!(shown["reasons"], json!([]));
        let replies = shown["replies"].as_array().map(Vec::len);
        assert_eq!(replies, Some(2 * (round + 1)));
    }
}

#[tokio::test]
async fn an_ordinary_reply_gets_an_answer_that_moves_the_thread_back_to_sent() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let thread = one.thread.as_str();
    let early = "They have not answered yet. Paste their reply in the thread first.";
    let refused = refuses(&world, thread, "reply-draft").await;
    assert_eq!(refused, (409, early.to_owned()));
    world.now += Duration::hours(1);
    let question = "Happy to look. Does it work for a salon with two chairs only?";
    let question = json!({ "text": question, "origin": "agent" });
    let replied = paste(&world, thread, question).await;
    assert_eq!(
        json!([
            replied["state"],
            replied["reasons"],
            replied["replies"][0]["origin"]
        ]),
        json!(["replied", [], "agent"])
    );

    let answer = step(&world, thread, "reply-draft").await;
    let told = json!([
        answer["purpose"],
        answer["threadId"],
        answer["state"],
        answer["subject"],
        answer["recipient"],
        answer["recipientName"]
    ]);
    let expected = json!([
        "answer",
        one.sent["threadId"],
        "draft",
        "Re: A tenth app for your list",
        "editor@blog.example.org",
        "Dana"
    ]);
    assert_eq!(told, expected);
    assert_eq!(codes(&answer), ["missing-body"]);
    let again = step(&world, thread, "reply-draft").await;
    assert_eq!(again["id"], answer["id"]);
    let refused = refuses(&world, thread, "follow-up").await;
    let open = "Finish the open message to this prospect first: send it, or skip it.";
    assert_eq!(refused, (409, open.to_owned()));

    world.now += Duration::hours(1);
    let reply = "Yes. You asked \"does it work for a salon with two chairs only\" and it does.";
    let answered = send_out(&world, &answer, reply).await;
    assert_eq!(
        (&answered["state"], &answered["purpose"]),
        (&json!("sent"), &json!("answer"))
    );
    let shown = world.get(thread).await;
    assert_eq!(
        (&shown["state"], &shown["followUpsSent"]),
        (&json!("sent"), &json!(0))
    );
    let messages = shown["messages"].as_array().expect("the messages");
    let messages: Vec<Value> = messages
        .iter()
        .map(|message| json!([message["purpose"], message["state"]]))
        .collect();
    assert_eq!(
        Value::from(messages),
        json!([["pitch", "sent"], ["answer", "sent"]])
    );
    assert_eq!(world.get("pitches").await["total"], 2);
}

#[tokio::test]
async fn an_answer_quotes_nothing_nobody_wrote() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    world.now += Duration::hours(1);
    let question = json!({ "text": "Does it work for a salon with two chairs only?" });
    paste(&world, &one.thread, question).await;
    let answer = step(&world, &one.thread, "reply-draft").await;
    let invented = json!({ "body": "You wrote \"we would pay for a tool like this one\" to me." });
    let (status, invented) = edit(&world, &answer, invented).await;
    assert_eq!(status, StatusCode::OK, "{invented}");
    assert!(
        codes(&invented).contains(&"quote-not-on-page"),
        "{invented}"
    );
    let page = "You wrote \"We tested each app with a small salon team\" on the page, and it does.";
    let (_, quoted) = edit(&world, &invented, json!({ "body": page })).await;
    assert_eq!(codes(&quoted), Vec::<&str>::new());
}

#[tokio::test]
async fn a_follow_up_waits_for_its_delay_and_stops_at_the_limit() {
    let mut world = ready().await;
    let settings = "outreach/follow-up-settings";
    assert_eq!(world.get(settings).await, json!({ "days": 5, "limit": 2 }));
    let days = "Wait between 2 and 30 days before a follow-up.";
    let most = "Send 0, 1 or 2 follow-ups at most.";
    for (wanted, sentence) in [
        (json!({ "days": 1, "limit": 2 }), days),
        (json!({ "days": 31, "limit": 2 }), days),
        (json!({ "days": 3, "limit": 3 }), most),
        (json!({ "days": 3 }), most),
    ] {
        let refused = world.refused(Method::PUT, settings, Some(wanted)).await;
        assert_eq!(refused, (400, sentence.to_owned()));
    }
    let wanted = json!({ "days": 3, "limit": 1 });
    assert_eq!(world.put(settings, wanted.clone()).await, wanted);
    assert_eq!(world.get(settings).await, wanted);

    let one = opened(&mut world, LISTED).await;
    let thread = one.thread.as_str();
    let (status, early) = refuses(&world, thread, "follow-up").await;
    let due = (world.now + Duration::days(3)).date();
    let sentence = format!(
        "A follow-up is due on {due}. Wait until then, or shorten the delay under follow-up settings."
    );
    assert_eq!((status, early), (409, sentence));

    world.now += Duration::days(4);
    let listed = world.get("outreach").await;
    assert_eq!(
        (
            &listed["followUpsDue"],
            &listed["threads"][0]["followUpDue"]
        ),
        (&json!(1), &json!(true))
    );
    let follow_up = step(&world, thread, "follow-up").await;
    assert_eq!(
        json!([
            follow_up["purpose"],
            follow_up["subject"],
            follow_up["threadId"]
        ]),
        json!([
            "follow-up",
            "Re: A tenth app for your list",
            one.sent["threadId"]
        ])
    );
    let again = step(&world, thread, "follow-up").await;
    assert_eq!(again["id"], follow_up["id"]);
    let another = Some(json!({ "prospectId": one.page }));
    let refused = world.refused(Method::POST, "pitches", another).await;
    assert_eq!(refused, (409, WAITING.to_owned()));

    let nudge = "Hi Dana, did my note about Slotwise reach you? Happy to answer any question.";
    send_out(&world, &follow_up, nudge).await;
    let nudged = world.get(thread).await;
    let told = json!([
        nudged["state"],
        nudged["followUpsSent"],
        nudged["followUpDueAt"],
        nudged["readsAsNoAnswer"]
    ]);
    assert_eq!(told, json!(["sent", 1, null, false]));

    world.now += Duration::days(4);
    let all = "This thread already got every follow-up your settings allow. Mark it no-answer if nothing comes.";
    let refused = refuses(&world, thread, "follow-up").await;
    assert_eq!(refused, (409, all.to_owned()));
    assert_eq!(world.get(thread).await["readsAsNoAnswer"], true);
    change(&world, thread, json!({ "state": "no-answer" })).await;
    let listed = world.get("outreach?state=no-answer").await;
    assert_eq!(listed["total"], 1);

    world.put(settings, json!({ "days": 3, "limit": 0 })).await;
    let off = opened(&mut world, "https://reviews.example.net/best-booking").await;
    world.now += Duration::days(10);
    let refused = refuses(&world, &off.thread, "follow-up").await;
    let sentence =
        "Follow-ups are off for this project. Allow one under follow-up settings to send it.";
    assert_eq!(refused, (409, sentence.to_owned()));
}

#[tokio::test]
async fn a_message_that_waits_goes_nowhere_once_they_answered_or_declined() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let thread = one.thread.as_str();
    world.now += Duration::days(6);
    let follow_up = step(&world, thread, "follow-up").await;
    let nudge = "Hi Dana, did my note about Slotwise reach you? Happy to answer any question.";
    let (_, written) = edit(&world, &follow_up, json!({ "body": nudge })).await;
    let path = format!("pitches/{}", id_of(&follow_up));
    let version = json!({ "contentHash": written["contentHash"] });
    let approve = format!("{path}/approve");
    world.post(&approve, version.clone()).await;
    let steps = [
        (Method::POST, approve, Some(version)),
        (Method::GET, format!("{path}/handoff"), None),
    ];

    let declined = "This thread is declined, so no follow-up is due. Set it back to sent if you still wait for an answer.";
    change(&world, thread, json!({ "state": "declined" })).await;
    for (method, path, body) in steps.clone() {
        let refused = world.refused(method, &path, body).await;
        assert_eq!(refused, (409, declined.to_owned()), "{path}");
    }
    change(&world, thread, json!({ "state": "sent" })).await;
    assert_eq!(world.get(&steps[1].1).await["state"], "approved");

    let reply = json!({ "text": "Happy to look. Does it work for a salon with two chairs only?" });
    paste(&world, thread, reply).await;
    let answered = "They answered. Draft an answer instead of a follow-up.";
    for (method, path, body) in steps {
        let refused = world.refused(method, &path, body).await;
        assert_eq!(refused, (409, answered.to_owned()), "{path}");
    }
    let shown = world.get(thread).await;
    assert_eq!(
        json!([shown["state"], shown["followUpsSent"]]),
        json!(["replied", 0])
    );
}

#[tokio::test]
async fn a_message_that_went_out_is_recorded_and_the_thread_keeps_what_they_said() {
    let nudge = "Hi Dana, did my note about Slotwise reach you? Happy to answer any question.";
    for state in ["replied", "declined"] {
        let mut world = ready().await;
        let one = opened(&mut world, LISTED).await;
        let thread = one.thread.as_str();
        world.now += Duration::days(6);
        let follow_up = step(&world, thread, "follow-up").await;
        let (_, written) = edit(&world, &follow_up, json!({ "body": nudge })).await;
        let path = format!("pitches/{}", id_of(&follow_up));
        let version = json!({ "contentHash": written["contentHash"] });
        world.post(&format!("{path}/approve"), version).await;
        world.get(&format!("{path}/handoff")).await;

        let crossed = json!({ "text": "Does it work for a salon with two chairs only?" });
        paste(&world, thread, crossed).await;
        change(&world, thread, json!({ "state": state })).await;
        let record = json!({ "contentHash": written["contentHash"], "via": "mail-app" });
        let sent = world.post(&format!("{path}/sent"), record).await;
        assert_eq!(sent["state"], "sent");
        let shown = world.get(thread).await;
        let told = json!([
            shown["state"],
            shown["followUpsSent"],
            shown["followUpDueAt"]
        ]);
        assert_eq!(told, json!([state, 1, null]));
    }
}

#[tokio::test]
async fn an_answer_goes_nowhere_once_they_declined() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let thread = one.thread.as_str();
    world.now += Duration::hours(1);
    let question = json!({ "text": "Does it work for a salon with two chairs only?" });
    paste(&world, thread, question).await;
    let answer = step(&world, thread, "reply-draft").await;
    let (_, written) = edit(&world, &answer, json!({ "body": "Yes, it does." })).await;
    let version = json!({ "contentHash": written["contentHash"] });
    let approve = format!("pitches/{}/approve", id_of(&answer));
    change(&world, thread, json!({ "state": "declined" })).await;
    let refused = world
        .refused(Method::POST, &approve, Some(version.clone()))
        .await;
    let declined = "This thread is declined. Set it back to replied if you want to answer them.";
    assert_eq!(refused, (409, declined.to_owned()));
    change(&world, thread, json!({ "state": "replied" })).await;
    assert_eq!(world.post(&approve, version).await["state"], "approved");
}

#[tokio::test]
async fn threads_with_a_follow_up_due_stand_first() {
    let mut world = ready().await;
    let old = opened(&mut world, LISTED).await;
    world.now += Duration::days(6);
    let new = opened(&mut world, "https://reviews.example.net/best-booking").await;
    let order = |listed: &Value| {
        let threads = listed["threads"].as_array().expect("the threads");
        let threads = threads.iter().map(|thread| thread["id"].clone());
        threads.collect::<Value>()
    };
    let (old, new) = (&old.sent["threadId"], &new.sent["threadId"]);
    let listed = world.get("outreach").await;
    assert_eq!(order(&listed), json!([old, new]));
    assert_eq!(listed["followUpsDue"], 1);
    let off = json!({ "days": 5, "limit": 0 });
    world.put("outreach/follow-up-settings", off).await;
    let listed = world.get("outreach").await;
    assert_eq!(order(&listed), json!([new, old]), "then the latest changed");
    let second = world.get("outreach?limit=1&offset=1").await;
    assert_eq!(order(&second), json!([old]));
    assert_eq!(second["total"], 2);
}

#[tokio::test]
async fn a_reply_giving_another_address_redirects_the_thread_to_a_new_pitch() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let thread = one.thread.as_str();
    let pointed = "Write to Sam at sam@blog.example.org, who runs the list now.";
    let pointed = paste(&world, thread, json!({ "text": pointed })).await;
    assert_eq!(pointed["state"], "replied");
    let path = format!("{thread}/redirect");
    let ask = |recipient: &str| Some(json!({ "recipient": recipient }));
    let refused = world.refused(Method::POST, &path, ask("not an address"));
    let sentence = "Give the new recipient as an e-mail address.";
    assert_eq!(refused.await, (400, sentence.to_owned()));

    world.put_into(&one.page, ProspectState::Open).await;
    let refused = world.refused(Method::POST, &path, ask("sam@blog.example.org"));
    let sentence = "Shortlist this prospect first. Pitches go only to pages you chose.";
    assert_eq!(refused.await, (409, sentence.to_owned()));
    world.put_into(&one.page, ProspectState::Shortlisted).await;

    let sam = json!({ "recipient": " Sam@Blog.example.org ", "recipientName": "Sam" });
    let fresh = world.post(&path, sam).await;
    let told = json!([
        fresh["purpose"],
        fresh["threadId"],
        fresh["state"],
        fresh["recipient"],
        fresh["recipientName"],
        fresh["subject"],
        fresh["pageRead"]
    ]);
    let expected = json!([
        "pitch",
        null,
        "draft",
        "sam@blog.example.org",
        "Sam",
        "",
        true
    ]);
    assert_eq!(told, expected);
    assert_ne!(fresh["id"], one.sent["id"]);
    assert_eq!(world.get(thread).await["state"], "redirected");
    let refused = world.refused(Method::POST, &path, ask("tips@blog.example.org"));
    let sentence =
        "This thread was already redirected. Use the pitch it opened for the new address.";
    assert_eq!(refused.await, (409, sentence.to_owned()));
    let again = json!({ "prospectId": one.page });
    assert_eq!(world.post("pitches", again).await["id"], fresh["id"]);

    let next = send_out(&world, &fresh, &BODY.replace("Hi Dana", "Hi Sam")).await;
    assert!(next["threadId"].is_string());
    assert_ne!(next["threadId"], one.sent["threadId"]);
    let listed = world
        .get(&format!("outreach?prospectId={}", one.page))
        .await;
    let counts = &listed["counts"];
    assert_eq!(
        json!([listed["total"], counts["sent"], counts["redirected"]]),
        json!([2, 1, 1])
    );
}

#[tokio::test]
async fn a_thread_that_declined_is_not_redirected_until_a_person_takes_the_no_back() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let thread = one.thread.as_str();
    let no = "No thanks. Ask sam@blog.example.org about other lists.";
    paste(&world, thread, json!({ "text": no })).await;
    change(&world, thread, json!({ "state": "declined" })).await;
    let path = format!("{thread}/redirect");
    let sam = json!({ "recipient": "sam@blog.example.org" });
    let refused = world.refused(Method::POST, &path, Some(sam.clone())).await;
    let sentence = "This prospect declined in its thread. Change the thread's state if they change their mind.";
    assert_eq!(refused, (409, sentence.to_owned()));
    assert_eq!(world.get(thread).await["state"], "declined");
    let listed = world.get("pitches").await;
    assert_eq!(listed["total"], 1, "no pitch was opened");

    change(&world, thread, json!({ "state": "replied" })).await;
    assert_eq!(world.post(&path, sam).await["purpose"], "pitch");
    assert_eq!(world.get(thread).await["state"], "redirected");
}

#[tokio::test]
async fn only_a_person_takes_back_a_no() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    let thread = one.thread.as_str();
    let page = json!({ "state": "declined", "placementUrl": "https://blog.example.org/list" });
    let revision = change(&world, thread, page).await["revision"].clone();

    let sentence = "Only a person takes back a no. Ask them to change the state in the thread.";
    let back = json!({ "state": "replied", "revision": revision });
    let check = format!("{thread}/check");
    for (method, path, body) in [
        (Method::PATCH, thread, back.clone()),
        (Method::POST, check.as_str(), json!({})),
    ] {
        let (status, answer) = world.ask_as_agent(method, path, body).await;
        let told = (status, answer["message"].as_str());
        assert_eq!(told, (StatusCode::FORBIDDEN, Some(sentence)), "{path}");
    }
    let path = format!("/v1/projects/{}/{thread}", World::project().uuid());
    let key = operator_of(&World::owner().workspace);
    let by_key = send(&world.host(), &key, Method::PATCH, &path, Some(back)).await;
    assert_eq!(by_key.0, StatusCode::FORBIDDEN, "a program with a key");

    let note = json!({ "note": "Asked not to be written to.", "revision": revision });
    let (status, noted) = world.ask_as_agent(Method::PATCH, thread, note).await;
    assert_eq!(
        (status, &noted["state"]),
        (StatusCode::OK, &json!("declined"))
    );
    world.now += Duration::hours(1);
    let again = json!({ "text": "We changed our mind. Tell me more.", "origin": "agent" });
    let replies = format!("{thread}/replies");
    let (status, kept) = world.ask_as_agent(Method::POST, &replies, again).await;
    assert_eq!(
        (
            status,
            &kept["state"],
            kept["replies"].as_array().map(Vec::len)
        ),
        (StatusCode::CREATED, &json!("declined"), Some(1)),
        "the reply is kept and the no stands"
    );
    let taken_back = change(&world, thread, json!({ "state": "replied" })).await;
    assert_eq!(taken_back["state"], "replied");
}

#[tokio::test]
async fn a_redirect_leaves_the_thread_alone_while_another_message_is_open() {
    let mut world = ready().await;
    let one = opened(&mut world, LISTED).await;
    world.now += Duration::days(6);
    step(&world, &one.thread, "follow-up").await;
    let path = format!("{}/redirect", one.thread);
    let ask = Some(json!({ "recipient": "sam@blog.example.org" }));
    let refused = world.refused(Method::POST, &path, ask).await;
    let open = "Finish the open message to this prospect first: send it, or skip it.";
    assert_eq!(refused, (409, open.to_owned()));
    assert_eq!(world.get(&one.thread).await["state"], "sent");
}

#[tokio::test]
async fn the_report_lists_every_thread_oldest_first_without_the_replies() {
    let mut world = ready().await;
    let first = opened(&mut world, LISTED).await;
    world.now += Duration::hours(1);
    let other = "https://reviews.example.net/best-booking";
    let second = opened(&mut world, other).await;
    let reply = json!({ "text": "Sounds good, we will add it this week." });
    paste(&world, &first.thread, reply).await;
    let agreed = json!({ "state": "agreed", "placementUrl": LISTED });
    change(&world, &first.thread, agreed).await;

    let report = world.get("outreach/report").await;
    let lines = report.as_array().expect("the lines");
    let told: Vec<Value> = lines
        .iter()
        .map(|line| {
            json!([
                line["threadId"],
                line["state"],
                line["page"],
                line["followUpsSent"]
            ])
        })
        .collect();
    let expected = json!([
        [first.sent["threadId"], "agreed", LISTED, 0],
        [second.sent["threadId"], "sent", other, 0],
    ]);
    assert_eq!(Value::from(told), expected);
    let (line, waiting) = (&lines[0], &lines[1]);
    let told = json!([
        line["placementUrl"],
        line["recipient"],
        line["host"],
        line["sentAt"],
        line["placementCheckedAt"],
        line["placementProblem"]
    ]);
    let sent_at = &first.sent["sentAt"];
    let expected = json!([
        LISTED,
        "editor@blog.example.org",
        "blog.example.org",
        sent_at,
        null,
        null
    ]);
    assert_eq!(told, expected);
    assert!(line["lastReplyAt"].is_string());
    assert_eq!(waiting["lastReplyAt"], Value::Null);
    assert_eq!((line.get("text"), line.get("replies")), (None, None));
    assert!(!report.to_string().contains("Sounds good"));

    let paged = world.get("outreach/report?limit=1&offset=1").await;
    assert_eq!(paged.as_array().map(Vec::len), Some(1));
    assert_eq!(paged[0]["threadId"], second.sent["threadId"]);
}

/// As before, only an open pitch holds a second one to the site back. The person reads when the site was written to.
#[tokio::test]
async fn a_second_pitch_to_a_site_says_when_it_was_written_to() {
    let mut world = ready().await;
    let first = opened(&mut world, LISTED).await;
    let detail = |pitch: &Value| format!("pitches/{}", id_of(pitch));
    let before = world.get(&detail(&first.sent)).await;
    assert_eq!(before.get("siteWrittenAt"), None, "itself does not count");

    let other = "https://blog.example.org/every-app";
    let page = world.page(other, ProspectState::Shortlisted).await;
    let second = world.get(&detail(&prepare(&world, &page).await)).await;
    assert_eq!(second["siteWrittenAt"], first.sent["sentAt"]);
    let elsewhere = "https://lists.example.net/top-10-booking";
    let page = world.page(elsewhere, ProspectState::Shortlisted).await;
    let third = world.get(&detail(&prepare(&world, &page).await)).await;
    assert_eq!(third.get("siteWrittenAt"), None);

    let listed = world.get("pitches").await;
    let told = |pitch: &Value| {
        let pitches = listed["pitches"].as_array().expect("the pitches");
        let found = pitches.iter().find(|one| one["id"] == pitch["id"]);
        found.expect("the pitch").get("siteWrittenAt").cloned()
    };
    let last = Some(first.sent["sentAt"].clone());
    let read = [told(&first.sent), told(&second), told(&third)];
    assert_eq!(
        read,
        [None, last, None],
        "a list says it as the open pitch does"
    );
}
