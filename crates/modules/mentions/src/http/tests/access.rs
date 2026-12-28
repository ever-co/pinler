// SPDX-License-Identifier: Apache-2.0
//! Who may call what: a viewer reads, a visitor schedules nothing, no key of an account reaches the module, and the demo
//! reads no other site.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_auth::Grants;
use ever_pinler_core::id::{KeyId, PersonId};
use ever_pinler_core::name::ScopeName;
use ever_pinler_core::principal::{Caller, Person, Principal, Role};
use ever_pinler_http::POLICY_EXTENSION;
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_test_utils::{CountedIds, two_workspaces};
use serde_json::{Value, json};

use super::{Alone, a_project, alone, project_id, read, request};
use crate::MentionsModule;

const PROSPECT: &str = "prospects/00000000-0000-0000-0000-000000000000";
const READING: &str = "prospects/00000000-0000-0000-0000-000000000000/check";
const CONTACTS: &str = "prospects/00000000-0000-0000-0000-000000000000/contacts";
const REFRESHED: &str = "prospects/00000000-0000-0000-0000-000000000000/contacts/refresh";
const PITCH: &str = "pitches/00000000-0000-0000-0000-000000000000";
const DRAFT: &str = "pitches/00000000-0000-0000-0000-000000000000/draft";
const APPROVAL: &str = "pitches/00000000-0000-0000-0000-000000000000/approve";
const HANDOFF: &str = "pitches/00000000-0000-0000-0000-000000000000/handoff";
const SENT: &str = "pitches/00000000-0000-0000-0000-000000000000/sent";
const THREAD: &str = "outreach/00000000-0000-0000-0000-000000000000";
const PLACEMENT: &str = "outreach/00000000-0000-0000-0000-000000000000/check";
const REPLIES: &str = "outreach/00000000-0000-0000-0000-000000000000/replies";
const REPLY: &str =
    "outreach/00000000-0000-0000-0000-000000000000/replies/00000000-0000-0000-0000-000000000000";
const FOLLOW_UP: &str = "outreach/00000000-0000-0000-0000-000000000000/follow-up";
const ANSWER: &str = "outreach/00000000-0000-0000-0000-000000000000/reply-draft";
const REDIRECT: &str = "outreach/00000000-0000-0000-0000-000000000000/redirect";
const WRITE: &str = "pitches/00000000-0000-0000-0000-000000000000/write";
const SKIP: &str = "pitches/00000000-0000-0000-0000-000000000000/skip";
/// The addresses that name something the project does not have.
const UNKNOWN: [&str; 5] = [PROSPECT, CONTACTS, PITCH, HANDOFF, THREAD];

/// The operations after the address of the project, with a body each takes.
fn operations() -> [(Method, &'static str, Option<Value>); 44] {
    let list = json!({ "revision": 0, "questions": [], "competitors": ["rival.example"] });
    let track = json!({ "providerId": "made-up-answers", "intervalMinutes": 1440 });
    let lines = json!({ "addresses": ["lists.example.net/top"] });
    let targeting = json!({ "revision": 0, "skipReasons": [], "languages": ["en"] });
    let sites = json!({ "domains": ["example.org"] });
    let nil = "00000000-0000-0000-0000-000000000000";
    let version = json!({ "contentHash": "a".repeat(64) });
    let several = json!({ "pitches": [{ "pitchId": nil, "contentHash": "a".repeat(64) }] });
    let written = json!({ "revision": 1, "subject": "A tenth app", "body": "Hello" });
    let sent = json!({ "contentHash": "a".repeat(64), "via": "mail-app" });
    [
        (Method::PUT, "buyer-questions", Some(list)),
        (Method::GET, "buyer-questions", None),
        (Method::POST, "buyer-questions/suggestions", Some(json!({}))),
        (Method::POST, "buyer-questions/track", Some(track)),
        (Method::GET, "cited-pages", None),
        (Method::POST, "cited-pages/none/check", None),
        (Method::GET, "prospects", None),
        (Method::POST, "prospects/refresh", None),
        (Method::POST, "prospects/import", Some(lines)),
        (Method::GET, PROSPECT, None),
        (Method::PATCH, PROSPECT, Some(json!({ "state": "open" }))),
        (Method::POST, READING, None),
        (Method::PUT, "outreach/targeting", Some(targeting)),
        (Method::GET, "outreach/targeting", None),
        (
            Method::POST,
            "outreach/blocked-domains",
            Some(sites.clone()),
        ),
        (Method::GET, "outreach/blocked-domains", None),
        (
            Method::POST,
            "outreach/blocked-domains/unblock",
            Some(sites),
        ),
        (Method::GET, CONTACTS, None),
        (Method::POST, REFRESHED, None),
        (Method::GET, "outreach/sender", None),
        (
            Method::PUT,
            "outreach/sender",
            Some(json!({ "name": "Marie Laurent" })),
        ),
        (Method::GET, "pitches", None),
        (Method::POST, "pitches", Some(json!({ "prospectId": nil }))),
        (Method::GET, PITCH, None),
        (Method::PATCH, PITCH, Some(json!({ "revision": 1 }))),
        (Method::POST, DRAFT, Some(written)),
        (
            Method::POST,
            WRITE,
            Some(json!({ "writerId": "test-writer" })),
        ),
        (Method::POST, "pitches/approve", Some(several)),
        (Method::POST, APPROVAL, Some(version)),
        (Method::GET, HANDOFF, None),
        (Method::POST, SENT, Some(sent)),
        (
            Method::POST,
            SKIP,
            Some(json!({ "reason": "Not about salons" })),
        ),
        (Method::GET, "outreach/follow-up-settings", None),
        (
            Method::PUT,
            "outreach/follow-up-settings",
            Some(json!({ "days": 5, "limit": 2 })),
        ),
        (Method::GET, "outreach/report", None),
        (Method::GET, "outreach", None),
        (Method::GET, THREAD, None),
        (Method::PATCH, THREAD, Some(json!({ "revision": 1 }))),
        (Method::POST, REPLIES, Some(json!({ "text": "Hello" }))),
        (Method::DELETE, REPLY, None),
        (Method::POST, FOLLOW_UP, None),
        (Method::POST, ANSWER, None),
        (Method::POST, PLACEMENT, None),
        (
            Method::POST,
            REDIRECT,
            Some(json!({ "recipient": "sam@example.org" })),
        ),
    ]
}

fn by(caller: Caller) -> Principal {
    let [acme, _] = two_workspaces();
    Principal {
        workspace: acme,
        caller,
    }
}

fn person(role: Role) -> Person {
    let [acme, _] = two_workspaces();
    Person {
        id: PersonId(CountedIds::nth(0x7E)),
        own_workspace: acme.id,
        role,
    }
}

/// A project with an empty research beside it, which holds what answers cited.
async fn with_a_project() -> Alone {
    let mut server = alone().await;
    let [acme, _] = two_workspaces();
    let project = a_project(&acme, 1);
    let own = json!([{ "id": project.id, "workspace": acme.id, "domain": project.domain }]);
    server.projects.add(project);
    let data =
        json!({ "now": "2026-01-05T09:00:00Z", "projects": own, "runs": [], "cited_pages": {} });
    let data = FakeResearchData::from_file(&data.to_string()).expect("the research data");
    let host = server.again();
    server.host = host.offer::<dyn ResearchData>(Arc::new(data));
    server
}

/// The status and the sentence of every operation for this caller.
async fn answers(server: &Alone, caller: &Principal) -> Vec<(u16, String)> {
    let mut answers = Vec::new();
    for (method, path, body) in operations() {
        let path = format!("/v1/projects/{}/{path}", project_id(1).uuid());
        let sent = request(method, &path, body.map(|body| body.to_string()));
        let sent = server
            .host
            .send_guarded(&MentionsModule, Grants::default(), Some(caller), sent);
        let (status, answer) = read(sent.await).await;
        let sentence = answer["message"].as_str().unwrap_or_default();
        answers.push((status.as_u16(), sentence.to_owned()));
    }
    answers
}

#[tokio::test]
async fn a_viewer_reads_and_changes_nothing() {
    let server = with_a_project().await;
    let answers = answers(&server, &by(Caller::Account(person(Role::Viewer)))).await;
    let refused = "Viewers can read this workspace but not change it.";
    for ((method, path, _), (status, sentence)) in operations().into_iter().zip(answers) {
        if method == Method::GET {
            let is_unknown = UNKNOWN.contains(&path);
            let expected = if is_unknown { 404 } else { 200 };
            assert_eq!(status, expected, "{path}: {sentence}");
        } else {
            assert_eq!((status, sentence.as_str()), (403, refused), "{path}");
        }
    }
}

#[tokio::test]
async fn a_key_of_an_account_reaches_nothing() {
    let server = with_a_project().await;
    let scopes = ["read", "research", "write"].map(ScopeName::from_static);
    let key = by(Caller::IntegrationKey {
        id: KeyId(CountedIds::nth(0x4E)),
        scopes: BTreeSet::from(scopes),
    });
    let refused = "This integration key does not have access to this operation.";
    for (status, sentence) in answers(&server, &key).await {
        assert_eq!((status, sentence.as_str()), (403, refused));
    }
}

#[tokio::test]
async fn a_visitor_does_everything_but_schedule() {
    let server = with_a_project().await;
    let visitor = by(Caller::Visitor {
        person: person(Role::Owner),
        expires_at: None,
    });
    let answers = answers(&server, &visitor).await;
    let statuses: Vec<u16> = answers.iter().map(|(status, _)| *status).collect();
    let questions_and_pages = [200, 200, 200, 403, 200, 404];
    let prospects = [200, 200, 200, 404, 404, 404];
    let targeting = [200, 200, 200, 200, 200];
    let contacts_and_sender = [404, 404, 200, 200];
    let pitches = [200, 404, 404, 404, 404, 409, 200, 404, 404, 404, 404];
    let threads = [200, 200, 200, 200, 404, 404, 404, 404, 404, 404, 404, 404];
    let expected = [
        &questions_and_pages[..],
        &prospects,
        &targeting,
        &contacts_and_sender,
        &pitches,
        &threads,
    ];
    let expected = expected.concat();
    assert_eq!(statuses, expected, "{answers:?}");
    assert_eq!(answers[3].1, "Sign up to schedule recurring research.");
}

#[tokio::test]
async fn another_workspace_finds_no_project() {
    let server = with_a_project().await;
    let [_, birch] = two_workspaces();
    let stranger = Principal {
        workspace: birch,
        caller: Caller::LocalOwner,
    };
    for (status, sentence) in answers(&server, &stranger).await {
        assert_eq!((status, sentence.as_str()), (404, "Project was not found."));
    }
}

/// It asks no writing model either.
#[test]
fn the_demo_reads_no_other_site() {
    let (_, document, _) = crate::http::router().into_parts();
    let document = serde_json::to_value(document).expect("the document");
    let mut refused = Vec::new();
    for (path, methods) in document["paths"].as_object().expect("the paths") {
        for operation in methods.as_object().expect("the methods").values() {
            let sentence = &operation[POLICY_EXTENSION]["access"]["demo_unavailable"];
            if let Some(sentence) = sentence.as_str() {
                refused.push((path.as_str(), sentence));
            }
        }
    }
    let page = "/v1/projects/{id}/cited-pages/{pageId}/check";
    let prospect = "/v1/projects/{id}/prospects/{prospectId}/check";
    let sentence =
        "The demo does not read outside sites. Open your own workspace to read this page.";
    let contacts = "/v1/projects/{id}/prospects/{prospectId}/contacts/refresh";
    let pitches = "/v1/projects/{id}/pitches";
    let placement = "/v1/projects/{id}/outreach/{threadId}/check";
    refused.sort_unstable();
    let expected = [page, pitches, prospect, contacts, placement].map(|path| (path, sentence));
    let mut expected = expected.to_vec();
    let write = "/v1/projects/{id}/pitches/{pitchId}/write";
    let no_model =
        "The demo does not write with AI. Open your own workspace to use a connected writer.";
    expected.push((write, no_model));
    expected.sort_unstable();
    assert_eq!(refused, expected);
}

#[tokio::test]
async fn a_page_of_the_web_app_reaches_every_operation() {
    let server = with_a_project().await;
    let owner = by(Caller::LocalOwner);
    for (method, path, body) in operations() {
        let path = format!("/v1/projects/{}/{path}", project_id(1).uuid());
        let sent = request(method, &path, body.map(|body| body.to_string()));
        let grants = Grants::default();
        let sent = server
            .host
            .send_from_page(&MentionsModule, grants, Some(&owner), sent);
        let (status, answer) = read(sent.await).await;
        assert_ne!(status, StatusCode::FORBIDDEN, "{path}: {answer}");
        let unknown = [
            "This page is not among the pages answers cited for this project.",
            "This prospect is not in this project.",
            "This pitch is not in this project.",
            "This thread is not in this project.",
        ];
        let says_what = unknown.iter().any(|unknown| answer["message"] == *unknown);
        let is_known = status != StatusCode::NOT_FOUND || says_what;
        assert!(is_known, "{path}: {answer}");
    }
}
