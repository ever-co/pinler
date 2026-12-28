// SPDX-License-Identifier: Apache-2.0
//! The tools of mentions as an agent uses them, over the protocol: each does its work once and refuses once, in the
//! words the agent reads. The calls follow one mention, from the first question to the page that names the product. They
//! come with the access key, except the ones a person says yes to in the chat.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use ever_pinler_auth::Grants;
use ever_pinler_mod_mentions::MentionsModule;
use ever_pinler_model_api::ChatReply;
use ever_pinler_module_api::{Module as _, tools_of};
use ever_pinler_plugin_model_fake::{FakeModel, Scripted};
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use super::{BEST, LISTED, PITCH, PROJECT, Server, WITH_THE_PRODUCT, owner};
use crate::agent::Agent;

const NOBODY: &str = "00000000-0000-0000-0000-000000000000";
const NO_PROJECT: (u16, &str) = (404, "Project was not found.");
const NO_PROSPECT: (u16, &str) = (404, "This prospect is not in this project.");
const NO_PITCH: (u16, &str) = (404, "This pitch is not in this project.");
const NO_THREAD: (u16, &str) = (404, "This thread is not in this project.");
const BY_A_PERSON: (u16, &str) = (403, "A person approves this.");

/// The calls of one agent about the project of the first workspace.
struct Walk {
    server: Arc<Server>,
    agent: Agent,
    /// Whether the calls come from the chat, with the session of the person who said yes to them.
    in_the_chat: Arc<AtomicBool>,
    /// The tools that did their work, and the ones that refused.
    done: Mutex<BTreeSet<String>>,
    refused: Mutex<BTreeSet<String>>,
}

fn keep(tools: &Mutex<BTreeSet<String>>, tool: &str) {
    let mut tools = tools.lock().unwrap_or_else(PoisonError::into_inner);
    tools.insert(tool.to_owned());
}

/// The input with the project it is about.
fn about(project: u128, input: &Value) -> Value {
    let mut input = input.clone();
    input["projectId"] = json!(Uuid::from_u128(project));
    input
}

fn text_of<'a>(record: &'a Value, name: &str) -> &'a str {
    record[name].as_str().expect("a text")
}

impl Walk {
    async fn new() -> Self {
        let writer = FakeModel::default();
        let written = json!({ "subject": "A tenth app", "body": PITCH });
        let written = Scripted::reply(ChatReply::text(written.to_string()));
        writer.answer(written).expect("an answer");
        let server = Arc::new(Server::with_writer(writer).await);
        let asked = server.clone();
        let in_the_chat = Arc::new(AtomicBool::new(false));
        let has_a_session = in_the_chat.clone();
        let api = Router::new().fallback(move |request: Request<Body>| {
            let server = asked.clone();
            let caller = if has_a_session.load(Ordering::Relaxed) {
                owner()
            } else {
                operator_of(&two_workspaces()[0])
            };
            async move {
                let answer = server.mentions.send_guarded(
                    &MentionsModule,
                    Grants::default(),
                    Some(&caller),
                    request,
                );
                answer.await
            }
        });
        Self {
            server,
            agent: Agent::new(&MentionsModule, api),
            in_the_chat,
            done: Mutex::default(),
            refused: Mutex::default(),
        }
    }

    /// The tool does its work, and its answer has these members.
    async fn does(&self, tool: &str, input: Value, expected: Value) -> Value {
        let (text, is_error) = self.agent.call(tool, &about(PROJECT, &input)).await;
        assert!(!is_error, "{tool}: {text}");
        let answer: Value = serde_json::from_str(&text).expect("JSON");
        for (name, value) in expected.as_object().expect("members") {
            assert_eq!(&answer[name], value, "{tool}: {text}");
        }
        keep(&self.done, tool);
        answer
    }

    /// These calls happen in the chat, once a person said yes to them.
    async fn after_a_yes<T>(&self, calls: impl Future<Output = T>) -> T {
        self.in_the_chat.store(true, Ordering::Relaxed);
        let answer = calls.await;
        self.in_the_chat.store(false, Ordering::Relaxed);
        answer
    }

    /// The tool refuses with the sentence of the operation.
    async fn refuses(&self, tool: &str, input: Value, refusal: (u16, &str)) {
        self.refuses_in(PROJECT, tool, &input, refusal).await;
    }

    /// The tool finds nothing in a project of another workspace.
    async fn keeps_to_its_workspace(&self, tool: &str) {
        self.refuses_in(PROJECT + 1, tool, &json!({}), NO_PROJECT)
            .await;
    }

    async fn refuses_in(
        &self,
        project: u128,
        tool: &str,
        input: &Value,
        (status, sentence): (u16, &str),
    ) {
        let (text, is_error) = self.agent.call(tool, &about(project, input)).await;
        let told = format!("Research API returned HTTP {status}: {sentence}");
        assert_eq!((text, is_error), (told, true), "{tool}");
        keep(&self.refused, tool);
    }

    /// Writes the pitch that waits for the model.
    async fn write(&self) {
        let job = self.server.mentions.jobs().pop().expect("a job");
        let declared = MentionsModule.jobs();
        let of_kind = declared.iter().find(|one| one.kind == job.kind);
        let cx = self.server.mentions.context(&MentionsModule);
        let done = of_kind.expect("its handler").handler.run(&cx, &job).await;
        done.expect("the pitch is written");
    }
}

async fn ask_the_questions(walk: &Walk) {
    let list = |competitor: &str| json!({ "revision": 0, "questions": [BEST], "competitors": [competitor] });
    let no_site = "Give each competitor as its site, such as acme.com.";
    walk.refuses("save_buyer_questions", list("not a site"), (400, no_site))
        .await;
    let saved = json!({ "revision": 1, "competitors": ["rival.example"] });
    walk.does("save_buyer_questions", list("rival.example"), saved.clone())
        .await;
    let read = walk.does("get_buyer_questions", json!({}), saved).await;
    assert_eq!(read["questions"][0]["question"], BEST);
    walk.keeps_to_its_workspace("get_buyer_questions").await;
    let ideas = walk.does("suggest_buyer_questions", json!({}), json!({}));
    assert_ne!(ideas.await["suggestions"], json!([]));
    walk.keeps_to_its_workspace("suggest_buyer_questions").await;

    let route = |id: &str| json!({ "providerId": id, "intervalMinutes": 20160 });
    let unknown = "The selected provider does not support this capability.";
    walk.refuses("track_buyer_questions", route("nobody"), (400, unknown))
        .await;
    let priced = json!({ "toTrack": 1, "alreadyTracked": 0, "tracked": [] });
    walk.does("track_buyer_questions", route("made-up-answers"), priced)
        .await;
}

/// Finds the page an answer cites, and gives back the id of its prospect.
async fn find_the_page(walk: &Walk) -> String {
    walk.server.capture(BEST).await;
    let wrong = json!({ "owner": "someone" });
    let owners = "Give owner as project, competitor or other.";
    walk.refuses("list_cited_pages", wrong, (400, owners)).await;
    let cited = walk
        .does("list_cited_pages", json!({}), json!({ "total": 3 }))
        .await;
    let pages = cited["pages"].as_array().expect("pages");
    let page = pages.iter().find(|page| page["url"] == LISTED);
    let page = json!({ "pageId": page.expect("the article")["pageId"] });
    walk.does("check_cited_page", page, json!({ "url": LISTED }))
        .await;
    let one = pages.iter().find(|page| page["url"] == LISTED);
    let one = json!({ "pageId": one.expect("the article")["pageId"] });
    let alone = walk.does("list_cited_pages", one, json!({ "total": 1 }));
    assert_eq!(alone.await["pages"][0]["url"], LISTED);
    let unknown = json!({ "pageId": "a".repeat(64) });
    let not_cited = "This page is not among the pages answers cited for this project.";
    walk.refuses("check_cited_page", unknown, (404, not_cited))
        .await;

    walk.does("refresh_prospects", json!({}), json!({ "added": 1 }))
        .await;
    walk.keeps_to_its_workspace("refresh_prospects").await;
    let import = |addresses: Value| json!({ "addresses": addresses, "note": "A friend named it." });
    let added = json!({ "added": 1, "updated": 0, "refused": [] });
    let news = json!(["https://news.example.net/salons"]);
    walk.does("import_prospects", import(news), added).await;
    let nothing = "Paste at least one address.";
    walk.refuses("import_prospects", import(json!([])), (400, nothing))
        .await;
    let no_site = "Give host as a site, such as example.com.";
    let wrong = json!({ "host": "not a site" });
    walk.refuses("list_prospects", wrong, (400, no_site)).await;
    let listed = walk
        .does("list_prospects", json!({}), json!({ "total": 2 }))
        .await;
    let prospects = listed["prospects"].as_array().expect("prospects");
    let found = prospects.iter().find(|one| one["address"] == LISTED);
    text_of(found.expect("the article"), "id").to_owned()
}

async fn choose_the_page(walk: &Walk, prospect: &str) {
    let one = json!({ "prospectId": prospect });
    let nobody = json!({ "prospectId": NOBODY });
    for tool in [
        "check_prospect",
        "get_prospect",
        "refresh_prospect_contacts",
        "list_prospect_contacts",
    ] {
        walk.refuses(tool, nobody.clone(), NO_PROSPECT).await;
    }
    let read = walk.does("check_prospect", one.clone(), json!({ "address": LISTED }));
    assert_eq!(read.await["reading"]["state"], "found");
    let into = |state: &str| json!({ "prospectId": prospect, "state": state });
    let no_reason = "Say in a few words why you skip it, such as \"Not about salons\".";
    walk.refuses("update_prospect", into("skipped"), (400, no_reason))
        .await;
    let chosen = json!({ "state": "shortlisted" });
    walk.does("update_prospect", into("shortlisted"), chosen.clone())
        .await;
    walk.does("get_prospect", one.clone(), chosen).await;
    let contacts = json!({ "prospectId": prospect, "state": "found" });
    walk.does("refresh_prospect_contacts", one.clone(), contacts.clone())
        .await;
    walk.does("list_prospect_contacts", one, contacts).await;
}

async fn set_the_limits(walk: &Walk) {
    let english = json!({ "revision": 0, "languages": ["en"], "skipReasons": [] });
    let nothing = json!({ "revision": 0, "blockedDomains": [] });
    walk.does("get_outreach_targeting", json!({}), nothing)
        .await;
    walk.keeps_to_its_workspace("get_outreach_targeting").await;
    let saved = json!({ "revision": 1, "languages": ["en"] });
    walk.does("save_outreach_targeting", english.clone(), saved)
        .await;
    let stale = "The targeting changed since you opened it. Open it again, then save.";
    walk.refuses("save_outreach_targeting", english, (409, stale))
        .await;

    let sites = |sites: Value| json!({ "domains": sites });
    let spam = sites(json!(["spam.example"]));
    walk.does("block_domains", spam.clone(), spam.clone()).await;
    walk.does("list_blocked_domains", json!({}), spam.clone())
        .await;
    walk.keeps_to_its_workspace("list_blocked_domains").await;
    walk.refuses("unblock_domains", spam.clone(), BY_A_PERSON)
        .await;
    let unblocked = walk.does("unblock_domains", spam, sites(json!([])));
    walk.after_a_yes(unblocked).await;
    let none = (400, "Give at least one domain.");
    walk.refuses("block_domains", sites(json!([])), none).await;
    let nothing = walk.refuses("unblock_domains", sites(json!([])), none);
    walk.after_a_yes(nothing).await;

    walk.does("get_outreach_sender", json!({}), json!({ "sender": null }))
        .await;
    walk.keeps_to_its_workspace("get_outreach_sender").await;
    let sender = |name: &str| {
        json!({ "name": name, "company": "Slotwise", "postalAddress": "1 Example Street, Springfield",
            "optOut": "If you would rather not hear from me about this, reply and I will not write again." })
    };
    let no_name = "Give the sender's name in up to 120 characters.";
    walk.refuses("save_outreach_sender", sender(" "), (400, no_name))
        .await;
    let marie = sender("Marie Laurent");
    let saved = json!({ "sender": marie, "pitchesUpdated": 0 });
    walk.does("save_outreach_sender", marie, saved).await;

    let wait = |days: u8, limit: u8| json!({ "days": days, "limit": limit });
    walk.does("get_follow_up_settings", json!({}), wait(5, 2))
        .await;
    walk.keeps_to_its_workspace("get_follow_up_settings").await;
    let too_soon = "Wait between 2 and 30 days before a follow-up.";
    walk.refuses("save_follow_up_settings", wait(1, 1), (400, too_soon))
        .await;
    walk.does("save_follow_up_settings", wait(3, 1), wait(3, 1))
        .await;
}

/// Prepares a pitch, lets the model write it and edits it. Gives back the pitch.
async fn write_the_pitch(walk: &Walk, prospect: &str) -> Value {
    let to = |recipient: &str| json!({ "prospectId": prospect, "recipient": recipient, "recipientName": "Dana" });
    let no_address = "Give the recipient as an e-mail address.";
    walk.refuses("prepare_pitch", to("nobody"), (400, no_address))
        .await;
    let draft = json!({ "state": "draft", "purpose": "pitch", "approved": false });
    let pitch = walk
        .does("prepare_pitch", to("dana@blog.example.org"), draft)
        .await;
    let id = text_of(&pitch, "id");
    let write = |pitch: &str| json!({ "pitchId": pitch, "writerId": "test-writer" });
    walk.refuses("write_pitch", write(NOBODY), NO_PITCH).await;
    let queued = walk.does("write_pitch", write(id), json!({ "state": "draft" }));
    assert_eq!(queued.await["writing"]["state"], "queued");
    walk.write().await;
    let nobody = json!({ "pitchId": NOBODY });
    walk.refuses("get_pitch", nobody, NO_PITCH).await;
    let written = json!({ "subject": "A tenth app", "body": PITCH, "state": "draft" });
    let written = walk.does("get_pitch", json!({ "pitchId": id }), written);
    let written = written.await;

    let draft = |subject: &str| json!({ "pitchId": id, "revision": written["revision"], "subject": subject, "body": PITCH });
    let no_subject = "Keep the subject between 1 and 200 characters.";
    walk.refuses("submit_pitch_draft", draft(""), (400, no_subject))
        .await;
    let subject = "A tenth app for the list";
    let kept = json!({ "subject": subject, "state": "draft" });
    walk.does("submit_pitch_draft", draft(subject), kept).await
}

/// The pitch goes out once a person approved exactly its text. Gives back the id of its thread.
async fn send_the_pitch(walk: &Walk, pitch: &Value) -> String {
    let id = text_of(pitch, "id");
    let version = |pitch: &Value| json!({ "pitchId": id, "contentHash": pitch["contentHash"] });
    let sent = |pitch: &Value| {
        let mut sent = version(pitch);
        sent["via"] = json!("mail-app");
        sent
    };
    let one = json!({ "pitchId": id });
    let first = "Approve the pitch first. The hand-off gives only approved text.";
    walk.refuses("get_pitch_handoff", one.clone(), (409, first))
        .await;
    let before = "Approve the pitch before you record it as sent.";
    walk.refuses("record_pitch_sent", sent(pitch), (409, before))
        .await;
    let none = "pitches must contain at least 1 elements";
    let nothing = walk.refuses("approve_pitches", json!({ "pitches": [] }), (400, none));
    walk.after_a_yes(nothing).await;
    let both = json!({ "summary": { "approved": 1, "skipped": 0 } });
    let several = json!({ "pitches": [version(pitch)] });
    walk.refuses("approve_pitches", several.clone(), BY_A_PERSON)
        .await;
    let approved = walk.does("approve_pitches", several, both);
    walk.after_a_yes(approved).await;

    let mut edit = json!({ "pitchId": id, "revision": pitch["revision"] });
    edit["targetUrl"] = json!("not a page");
    let no_page = "Give the page you propose as a web address.";
    walk.refuses("update_pitch", edit, (400, no_page)).await;
    let approved = walk
        .does("get_pitch", one.clone(), json!({ "approved": true }))
        .await;
    let edit = json!({ "pitchId": id, "revision": approved["revision"], "subject": "A tenth app for your list" });
    let again = json!({ "state": "draft", "approved": false });
    let edited = walk.does("update_pitch", edit, again).await;
    let changed = "The pitch changed since you read it. Read it again and approve what you read.";
    let outdated = walk.refuses("approve_pitch", version(pitch), (409, changed));
    walk.after_a_yes(outdated).await;
    walk.refuses("approve_pitch", version(&edited), BY_A_PERSON)
        .await;
    let approved = json!({ "state": "approved" });
    let yes = walk.does("approve_pitch", version(&edited), approved.clone());
    walk.after_a_yes(yes).await;
    walk.does("get_pitch_handoff", one, approved).await;
    let gone = walk
        .does(
            "record_pitch_sent",
            sent(&edited),
            json!({ "state": "sent" }),
        )
        .await;

    let state = |state: &str| json!({ "state": state });
    let states = "Give state as draft, approved, sent or skipped.";
    walk.refuses("list_pitches", state("waiting"), (400, states))
        .await;
    walk.does("list_pitches", state("sent"), json!({ "total": 1 }))
        .await;
    text_of(&gone, "threadId").to_owned()
}

/// They answer, and what they agreed to appears on their page.
async fn follow_the_thread(walk: &Walk, thread: &str) {
    let one = json!({ "threadId": thread });
    let with = |more: Value| {
        let mut input = more;
        input["threadId"] = json!(thread);
        input
    };
    let waiting = json!({ "state": "waiting" });
    let states = "Give state as sent, replied, needs-you, agreed, live, removed, declined, no-answer or redirected.";
    walk.refuses("list_outreach", waiting, (400, states)).await;
    walk.does("list_outreach", json!({}), json!({ "total": 1 }))
        .await;
    let nobody = json!({ "threadId": NOBODY });
    walk.refuses("get_outreach_thread", nobody, NO_THREAD).await;
    walk.does(
        "get_outreach_thread",
        one.clone(),
        json!({ "state": "sent" }),
    )
    .await;

    let due = (TEST_NOW + Duration::days(3)).date();
    let early = format!(
        "A follow-up is due on {due}. Wait until then, or shorten the delay under follow-up settings."
    );
    walk.refuses("prepare_follow_up", one.clone(), (409, early.as_str()))
        .await;
    walk.server.mentions.clock().advance(Duration::days(4));
    let draft = |purpose: &str| json!({ "purpose": purpose, "state": "draft" });
    let nudge = walk
        .does("prepare_follow_up", one.clone(), draft("follow-up"))
        .await;
    let skip = |pitch: &Value, reason: &str| json!({ "pitchId": pitch["id"], "reason": reason });
    let no_reason = "Say why you skip it, in up to 300 characters.";
    walk.refuses("skip_pitch", skip(&nudge, " "), (400, no_reason))
        .await;
    let skipped = json!({ "state": "skipped" });
    walk.does(
        "skip_pitch",
        skip(&nudge, "They wrote back."),
        skipped.clone(),
    )
    .await;

    let silent = "They have not answered yet. Paste their reply in the thread first.";
    walk.refuses("draft_outreach_reply", one.clone(), (409, silent))
        .await;
    let question = "Does it work for a salon with two chairs only?";
    let unclear = json!({ "text": question, "receivedAt": "2026-03-02T09:30:00" });
    let zone = "Give when the reply arrived as a date and time with its time zone, such as 2026-12-20T09:30:00Z.";
    walk.refuses("record_outreach_reply", with(unclear), (400, zone))
        .await;
    let replied = json!({ "state": "replied" });
    let replied = walk
        .does(
            "record_outreach_reply",
            with(json!({ "text": question })),
            replied,
        )
        .await;
    let reply = &replied["replies"][0];
    assert_eq!(reply["origin"], "agent", "the tool says who pasted it");
    let answer = walk
        .does("draft_outreach_reply", one.clone(), draft("answer"))
        .await;
    walk.does(
        "skip_pitch",
        skip(&answer, "They changed it already."),
        skipped,
    )
    .await;
    let reply = with(json!({ "replyId": reply["id"] }));
    walk.does(
        "delete_outreach_reply",
        reply.clone(),
        json!({ "replies": [] }),
    )
    .await;
    let gone = "This reply is not in this thread.";
    walk.refuses("delete_outreach_reply", reply, (404, gone))
        .await;
}

async fn see_the_mention(walk: &Walk, thread: &str) {
    let one = json!({ "threadId": thread });
    let no_page = "Record the page that carries the mention first.";
    walk.refuses("check_placement", one.clone(), (409, no_page))
        .await;
    let read = walk
        .does("get_outreach_thread", one.clone(), json!({}))
        .await;
    let at = |page: &str| json!({ "threadId": thread, "revision": read["revision"], "state": "agreed", "placementUrl": page });
    let wrong = "Give the page that carries the mention as a web address.";
    walk.refuses("update_outreach_thread", at("not a page"), (400, wrong))
        .await;
    let agreed = json!({ "state": "agreed", "placementUrl": LISTED });
    walk.does("update_outreach_thread", at(LISTED), agreed)
        .await;
    walk.server.site.shows(WITH_THE_PRODUCT);
    walk.does("check_placement", one, json!({ "state": "live" }))
        .await;
    let report = walk.does("get_outreach_report", json!({}), json!({})).await;
    assert_eq!(report[0]["state"], "live", "{report}");
    walk.keeps_to_its_workspace("get_outreach_report").await;

    let to = |recipient: &str| json!({ "threadId": thread, "recipient": recipient });
    let no_address = "Give the new recipient as an e-mail address.";
    walk.refuses("redirect_outreach_thread", to("nobody"), (400, no_address))
        .await;
    let other = "desk@blog.example.org";
    let fresh = json!({ "recipient": other, "purpose": "pitch", "state": "draft" });
    walk.does("redirect_outreach_thread", to(other), fresh)
        .await;
}

#[tokio::test]
async fn every_tool_of_mentions_does_its_work_and_refuses_in_the_words_of_the_api() {
    let walk = Walk::new().await;
    ask_the_questions(&walk).await;
    let prospect = find_the_page(&walk).await;
    choose_the_page(&walk, &prospect).await;
    set_the_limits(&walk).await;
    let pitch = write_the_pitch(&walk, &prospect).await;
    let thread = send_the_pitch(&walk, &pitch).await;
    follow_the_thread(&walk, &thread).await;
    see_the_mention(&walk, &thread).await;

    let (tools, _) = tools_of(&MentionsModule);
    let tools: BTreeSet<String> = tools
        .iter()
        .map(|tool| tool.note.name.as_str().to_owned())
        .collect();
    assert_eq!(tools.len(), 44);
    let kept = |tools: Mutex<BTreeSet<String>>| tools.into_inner().expect("the tools");
    assert_eq!(kept(walk.done), tools, "each tool did its work");
    assert_eq!(kept(walk.refused), tools, "each tool refused");
}
