// SPDX-License-Identifier: Apache-2.0
//! The everyday commands with the built program: audits, rank, keywords, projects and the verbs of the API.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

use super::support::{KEY, PROJECT, Pinler, Reply, Seen, StandIn};

const RUN: &str = "9b2e4c1a-7d3f-4e8b-a1c5-6f0d2b8e4a17";

fn providers() -> Reply {
    Reply::json(
        200,
        &json!([
            {
                "id": "page-audit", "name": "Page audit", "configured": true, "capabilities": ["audit"],
                "operations": { "audit": { "metered": false, "fields": [{ "name": "url" }, { "name": "maxPages" }] } },
            },
            {
                "id": "serp", "name": "Search results", "configured": true, "capabilities": ["rank", "keywords"],
                "operations": {
                    "rank": { "metered": true, "fields": [{ "name": "keyword" }, { "name": "device" }] },
                    "keywords": { "metered": true, "fields": [{ "name": "keyword" }] },
                },
            },
        ]),
    )
    .header("X-Pinler-Integration-Scope", "research")
}

fn run(capability: &str, status: &str, input: &Value) -> Value {
    let observations = match capability {
        "rank" => {
            json!([{ "kind": "rank", "label": input["keyword"], "value": 4, "url": "https://example.com/crm", "details": { "state": "ranked" } }])
        }
        "keywords" => {
            json!([{ "kind": "keyword-suggestion", "label": "crm for salons", "value": null, "details": { "searchVolume": 880, "difficulty": 31 } }])
        }
        _ => {
            json!([{ "kind": "page", "label": "Title", "value": "Example", "url": "https://example.com/" }])
        }
    };
    let is_done = status == "completed";
    json!({
        "id": RUN, "projectId": PROJECT, "providerId": "page-audit", "capability": capability, "input": input,
        "status": status, "error": null,
        "observations": if is_done { observations } else { json!([]) },
        "recommendations": if is_done && capability == "audit" {
            json!([{ "title": "Add a meta description", "reason": "The page has none.", "evidence": [0], "priority": "high" }])
        } else { json!([]) },
        "cost": null, "createdAt": "2026-12-20T09:00:00Z",
    })
}

/// A server with one project whose runs end after the second look. `ending` is the state they end in.
fn research(ending: &'static str, error: &'static str) -> StandIn {
    let looks = Arc::new(AtomicUsize::new(0));
    let started = Arc::new(std::sync::Mutex::new(json!({})));
    StandIn::start(move |seen: &Seen| {
        let runs = format!("/v1/projects/{PROJECT}/runs");
        match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/v1/providers") => Some(providers()),
            ("POST", path) if path == runs => {
                let body = seen.body.clone().unwrap_or_default();
                *started.lock().expect("the run") = body.clone();
                Some(Reply::json(
                    202,
                    &run(
                        body["capability"].as_str().unwrap_or_default(),
                        "queued",
                        &body["input"],
                    ),
                ))
            }
            ("POST", path) if path.ends_with("/estimates") => Some(Reply::json(
                201,
                &json!({ "cost": { "currency": "USD", "minimum": 0.01, "maximum": 0.02, "mean": 0.015 } }),
            )),
            ("GET", path) if path == format!("{runs}/{RUN}") => {
                let body = started.lock().expect("the run").clone();
                let capability = body["capability"].as_str().unwrap_or_default().to_owned();
                let look = looks.fetch_add(1, Ordering::SeqCst);
                let status = if look == 0 { "running" } else { ending };
                let mut answer = run(&capability, status, &body["input"]);
                if status == "failed" {
                    answer["error"] = json!(error);
                }
                Some(Reply::json(200, &answer))
            }
            _ => None,
        }
    })
}

#[test]
fn a_page_of_a_project_is_audited_by_a_run_that_is_followed() {
    let server = research("completed", "");
    let pinler = Pinler::signed_in(&server.address);
    let ran = pinler.run(&[
        "audit",
        "https://www.example.com/",
        "--pages",
        "5",
        "--json",
    ]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    let audit = ran.json();
    assert_eq!(audit["mode"], "run");
    assert_eq!(audit["project"]["domain"], "example.com");
    assert_eq!(audit["findings"][0]["title"], "Add a meta description");
    assert_eq!(audit["findings"][0]["severity"], "error");
    assert_eq!(audit["findings"][0]["url"], "https://example.com/");
    let started = server
        .seen()
        .into_iter()
        .find(|seen| seen.method == "POST")
        .expect("a run");
    let body = started.body.expect("a document");
    assert_eq!(
        body["input"],
        json!({ "url": "https://www.example.com/", "maxPages": 5 })
    );
    let table = pinler.run(&["audit", "example.com", "--table"]);
    assert!(
        table.out.contains("Add a meta description"),
        "{}",
        table.out
    );
}

#[test]
fn any_other_page_gets_the_quick_check_without_a_key() {
    let server = StandIn::start(|seen| {
        let finding =
            json!({ "severity": "warning", "code": "title-long", "message": "The title is long." });
        match seen.path.as_str() {
            "/v1/public-tools/outline" | "/v1/public-tools/canonical" => Some(Reply::json(
                200,
                &json!({ "finalUrl": "https://example.org/", "findings": [finding] }),
            )),
            "/v1/public-tools/broken-links" => Some(Reply::json(
                200,
                &json!({ "finalUrl": "https://example.org/", "links": [{ "url": "https://example.org/gone", "outcome": "broken", "status": 404 }] }),
            )),
            _ => None,
        }
    });
    let pinler = Pinler::new(&server.address);
    let ran = pinler.run(&["audit", "example.org", "--json"]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    let audit = ran.json();
    assert_eq!(audit["mode"], "quick");
    assert_eq!(audit["findings"].as_array().map(Vec::len), Some(3));
    let asked: Vec<String> = server
        .seen()
        .iter()
        .map(|seen| seen.query["url"].clone())
        .collect();
    assert_eq!(asked, ["https://example.org/"; 3]);
    assert!(
        server
            .seen()
            .iter()
            .all(|seen| seen.header("authorization").is_none())
    );
}

#[test]
fn a_run_that_fails_ends_with_its_own_code() {
    for (error, code) in [
        ("The page did not answer.", 8),
        (
            "The tenant monthly metered-run limit has been reached. No provider call was made.",
            6,
        ),
    ] {
        let server = research("failed", error);
        let pinler = Pinler::signed_in(&server.address);
        let ran = pinler.run(&["audit", "https://example.com", "--json"]);
        assert_eq!(ran.code, code, "{}", ran.all());
        assert_eq!(ran.error()["error"]["message"], error);
    }
}

#[test]
fn a_run_that_costs_shows_its_price_and_needs_a_yes() {
    let server = research("completed", "");
    let pinler = Pinler::signed_in(&server.address);
    let refused = pinler.run(&["rank", "crm for salons"]);
    assert_eq!(refused.code, 4, "{}", refused.all());
    assert!(refused.err.contains("0.01 to 0.02 USD"), "{}", refused.err);
    let starts = |seen: &Seen| seen.method == "POST" && seen.path.ends_with("/runs");
    assert!(!server.seen().iter().any(starts));
    let ran = pinler.run(&["rank", "crm for salons", "--yes", "--json"]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert_eq!(
        ran.json()[0],
        json!({ "keyword": "crm for salons", "position": 4, "url": "https://example.com/crm", "state": "ranked", "runId": RUN })
    );
    let started = server.seen().into_iter().find(starts).expect("a run");
    assert_eq!(
        started.body.expect("a document")["input"],
        json!({ "keyword": "crm for salons" })
    );
}

#[test]
fn a_run_can_be_left_and_followed_later() {
    let server = research("completed", "");
    let pinler = Pinler::signed_in(&server.address);
    let ran = pinler.run(&["keywords", "crm", "--yes", "--no-wait", "--quiet"]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert_eq!(ran.out, format!("{RUN}\n"));
    let followed = pinler.run(&["runs", "follow", RUN, "--json"]);
    assert_eq!(followed.code, 0, "{}", followed.all());
    assert_eq!(followed.json()["status"], "completed");
}

#[test]
fn keyword_difficulty_needs_no_key() {
    let server = StandIn::start(|seen| {
        (seen.path == "/v1/public-tools/keyword-difficulty").then(|| {
            Reply::json(200, &json!({ "market": "us", "language": "en", "keywords": [{ "keyword": "crm", "difficulty": 72, "searchVolume": 90500 }] }))
        })
    });
    let pinler = Pinler::new(&server.address);
    let ran = pinler.run(&[
        "keywords",
        "crm",
        "--difficulty",
        "--market",
        "us",
        "--json",
    ]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert_eq!(ran.json()[0]["difficulty"], 72);
    let asked = &server.seen()[0];
    assert_eq!(
        asked.body,
        Some(json!({ "keywords": ["crm"], "market": "us" }))
    );
}

#[test]
fn a_new_project_is_chosen_and_used() {
    let server = StandIn::start(|seen| {
        (seen.method == "POST" && seen.path == "/v1/projects").then(|| {
            let body = seen.body.clone().unwrap_or_default();
            Reply::json(
                201,
                &json!({ "id": PROJECT, "name": body["name"], "domain": body["domain"] }),
            )
        })
    });
    let pinler = Pinler::signed_in(&server.address);
    let ran = pinler.run(&[
        "projects",
        "add",
        "https://www.example.com/pricing",
        "--json",
    ]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    let made = server
        .seen()
        .into_iter()
        .find(|seen| seen.method == "POST")
        .expect("made");
    assert_eq!(
        made.body,
        Some(json!({ "name": "example.com", "domain": "example.com" }))
    );
    let who = pinler.run(&["whoami", "--json"]).json();
    assert_eq!(who["project"]["domain"], "example.com");
    assert_eq!(
        pinler
            .run(&["projects", "use", "example.com", "--quiet"])
            .out,
        format!("{PROJECT}\n")
    );
}

#[test]
fn a_verb_is_an_operation_and_a_final_one_asks_first() {
    let server = StandIn::start(|seen| {
        let is_send = seen.path.ends_with("/submissions/s1/send");
        is_send.then(|| Reply::json(200, &json!({ "id": "s1", "state": "sent" })))
    });
    let pinler = Pinler::signed_in(&server.address);
    let listed = pinler.run(&["submit", "--json"]);
    assert_eq!(listed.code, 0, "{}", listed.all());
    let listed = listed.json();
    let names: Vec<&str> = listed
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| one["command"].as_str())
        .collect();
    assert!(names.contains(&"submit send"), "{names:?}");
    let refused = pinler.run(&["submit", "send", "s1"]);
    assert_eq!(refused.code, 4, "{}", refused.all());
    let sent = pinler.run(&["submit", "send", "s1", "--yes", "--json"]);
    assert_eq!(sent.code, 0, "{}", sent.all());
    assert_eq!(sent.json()["state"], "sent");
    let wrong = pinler.run(&["submit", "sned"]);
    assert_eq!(wrong.code, 2);
    assert!(wrong.err.contains("pinler submit send"), "{}", wrong.err);
    assert!(!sent.all().contains(KEY));
}

#[test]
fn a_pitch_is_approved_by_the_hash_of_the_text_that_was_read() {
    let approve = format!("/v1/projects/{PROJECT}/pitches/p1/approve");
    let asked = approve.clone();
    let read_hash = "a".repeat(64);
    let hash = read_hash.clone();
    let server = StandIn::start(move |seen| {
        let pitch =
            json!({ "id": "p1", "state": "approved", "approved": true, "contentHash": hash });
        let is_yes = seen.method == "POST" && seen.path == asked;
        is_yes.then(|| Reply::json(200, &pitch))
    });
    let pinler = Pinler::signed_in(&server.address);
    let bare = pinler.run(&["mentions", "approve", "--json"]);
    assert_ne!(bare.code, 0, "{}", bare.all());
    let approved = pinler.run(&["mentions", "approve", &read_hash, "p1", "--json"]);
    assert_eq!(approved.code, 0, "{}", approved.all());
    assert_eq!(approved.json()["state"], "approved");
    let sent: Vec<_> = server
        .seen()
        .into_iter()
        .filter(|seen| seen.path == approve)
        .collect();
    assert_eq!(
        sent.len(),
        1,
        "nothing is approved without the hash and the pitch"
    );
    assert_eq!(sent[0].body, Some(json!({ "contentHash": read_hash })));
}

#[test]
fn the_product_site_is_checked_before_the_first_submission_by_submit_readiness() {
    let readiness = format!("/v1/projects/{PROJECT}/submissions/readiness");
    let asked = readiness.clone();
    // The operation is new, so the stand-in serves the document of the new server.
    let server = StandIn::start(move |seen| {
        if seen.method == "GET" && seen.path == "/openapi.yaml" {
            let document = include_str!("../../../../contracts/openapi/pinler-api.v1.json");
            return Some(Reply::text(200, "application/yaml", document));
        }
        let privacy =
            json!({ "key": "privacyPage", "state": "missing", "needed": true, "url": null });
        let report = json!({
            "site": "https://example.com",
            "ready": false,
            "checks": [privacy],
            "readAt": "2026-12-15T09:00:00Z",
        });
        let is_report = seen.method == "GET" && seen.path == asked;
        is_report.then(|| Reply::json(200, &report))
    });
    let pinler = Pinler::signed_in(&server.address);
    let read = pinler.run(&["submit", "readiness", "--json"]);
    assert_eq!(read.code, 0, "{}", read.all());
    assert_eq!(read.json()["checks"][0]["key"], "privacyPage");
    let seen = server.seen();
    assert!(
        seen.iter().any(|one| one.path == readiness),
        "the report was read"
    );
}

#[test]
fn the_destinations_of_the_weekly_look_are_listed_by_submit_found() {
    let found = format!("/v1/projects/{PROJECT}/destination-candidates/found");
    let asked = found.clone();
    // The operation is new, so the stand-in serves the document of the new server.
    let server = StandIn::start(move |seen| {
        if seen.method == "GET" && seen.path == "/openapi.yaml" {
            let document = include_str!("../../../../contracts/openapi/pinler-api.v1.json");
            return Some(Reply::text(200, "application/yaml", document));
        }
        let site = json!({
            "kind": "site",
            "key": "reviews.example.org",
            "url": "https://reviews.example.org",
            "mentions": 5,
            "firstSeenAt": "2026-12-15T06:00:00Z",
            "lastSeenAt": "2026-12-15T06:00:00Z",
            "isNew": true,
        });
        let list = json!({
            "lookedAt": "2026-12-15T06:00:00Z",
            "nextLookAt": "2026-12-22T06:00:00Z",
            "destinations": [site],
        });
        let is_list = seen.method == "GET" && seen.path == asked;
        is_list.then(|| Reply::json(200, &list))
    });
    let pinler = Pinler::signed_in(&server.address);
    let read = pinler.run(&["submit", "found", "--json"]);
    assert_eq!(read.code, 0, "{}", read.all());
    assert_eq!(read.json()["destinations"][0]["key"], "reviews.example.org");
    let seen = server.seen();
    assert!(
        seen.iter().any(|one| one.path == found),
        "the list was read"
    );
}

#[test]
fn the_product_site_since_the_campaign_started_is_read_by_submit_authority() {
    let authority = format!("/v1/projects/{PROJECT}/submissions/campaign/authority");
    let asked = authority.clone();
    // The operation is new, so the stand-in serves the document of the new server.
    let server = StandIn::start(move |seen| {
        if seen.method == "GET" && seen.path == "/openapi.yaml" {
            let document = include_str!("../../../../contracts/openapi/pinler-api.v1.json");
            return Some(Reply::text(200, "application/yaml", document));
        }
        let reading = json!({ "value": 30, "readAt": "2026-12-12", "runId": "r1" });
        let answer = json!({
            "site": "example.com",
            "startedAt": "2026-12-01T09:00:00Z",
            "points": [{ "at": "2026-12-01T09:00:00Z", "referringDomains": reading }],
        });
        let is_read = seen.method == "GET" && seen.path == asked;
        is_read.then(|| Reply::json(200, &answer))
    });
    let pinler = Pinler::signed_in(&server.address);
    let read = pinler.run(&["submit", "authority", "--json"]);
    assert_eq!(read.code, 0, "{}", read.all());
    assert_eq!(read.json()["points"][0]["referringDomains"]["value"], 30);
    let seen = server.seen();
    assert!(
        seen.iter().any(|one| one.path == authority),
        "the readings were asked"
    );
}

#[test]
fn a_local_listing_is_added_by_its_address_alone_with_submit_local_add() {
    let listings = format!("/v1/projects/{PROJECT}/local-listings");
    let asked = listings.clone();
    // The operation is new, so the stand-in serves the document of the new server.
    let server = StandIn::start(move |seen| {
        if seen.method == "GET" && seen.path == "/openapi.yaml" {
            let document = include_str!("../../../../contracts/openapi/pinler-api.v1.json");
            return Some(Reply::text(200, "application/yaml", document));
        }
        let listing = json!({
            "id": "l1", "site": "example.com", "url": "https://example.com/biz/harbor", "state": "matches",
            "nameSeen": true, "addressSeen": true, "phoneSeen": true, "checkedAt": "2026-12-18T09:00:00Z",
        });
        let answer = json!({ "business": null, "listings": [listing], "toAdd": [] });
        let is_add = seen.method == "POST" && seen.path == asked;
        is_add.then(|| Reply::json(200, &answer))
    });
    let pinler = Pinler::signed_in(&server.address);
    let added = pinler.run(&[
        "submit",
        "local-add",
        "https://example.com/biz/harbor",
        "--json",
    ]);
    assert_eq!(added.code, 0, "{}", added.all());
    assert_eq!(added.json()["listings"][0]["state"], "matches");
    let sent = server.seen().into_iter().find(|seen| seen.path == listings);
    let body = sent.and_then(|seen| seen.body);
    assert_eq!(
        body,
        Some(json!({ "url": "https://example.com/biz/harbor" }))
    );
}

#[test]
fn a_page_where_a_release_went_live_is_followed_by_its_address_with_press_pickup_add() {
    let pickups = format!("/v1/projects/{PROJECT}/press-releases/r1/pickups");
    let asked = pickups.clone();
    // The operation is new, so the stand-in serves the document of the new server.
    let server = StandIn::start(move |seen| {
        if seen.method == "GET" && seen.path == "/openapi.yaml" {
            let document = include_str!("../../../../contracts/openapi/pinler-api.v1.json");
            return Some(Reply::text(200, "application/yaml", document));
        }
        let pickup = json!({
            "id": "p1", "site": "daily.test", "url": "https://daily.test/tech/example", "state": "live",
            "linkHref": null, "linkRel": [], "indexable": true, "referringDomains": null,
            "checkedAt": "2026-12-18T09:00:00Z",
        });
        let answer = json!({ "outlets": [], "pickups": [pickup] });
        let is_add = seen.method == "POST" && seen.path == asked;
        is_add.then(|| Reply::json(200, &answer))
    });
    let pinler = Pinler::signed_in(&server.address);
    let added = pinler.run(&[
        "press",
        "pickup-add",
        "https://daily.test/tech/example",
        "r1",
        "--json",
    ]);
    assert_eq!(added.code, 0, "{}", added.all());
    assert_eq!(added.json()["pickups"][0]["state"], "live");
    let sent = server.seen().into_iter().find(|seen| seen.path == pickups);
    let body = sent.and_then(|seen| seen.body);
    assert_eq!(
        body,
        Some(json!({ "url": "https://daily.test/tech/example" }))
    );
}

#[test]
fn a_campaign_is_copied_and_every_project_read_with_the_submit_verbs() {
    let copies = format!("/v1/projects/{PROJECT}/submission-campaign/copies");
    let asked = copies.clone();
    let other = "0b5a1c3e-7d2f-4e8a-9c41-2f6b8d0e1a37";
    // The operations are new, so the stand-in serves the document of the new server.
    let server = StandIn::start(move |seen| {
        if seen.method == "GET" && seen.path == "/openapi.yaml" {
            let document = include_str!("../../../../contracts/openapi/pinler-api.v1.json");
            return Some(Reply::text(200, "application/yaml", document));
        }
        if seen.method == "POST" && seen.path == asked {
            let copy = json!({ "projectId": other, "proposed": 3, "dropped": 1 });
            return Some(Reply::json(200, &json!({ "copies": [copy] })));
        }
        let entries = json!({
            "prepared": 2, "sending": 0, "needsYou": 0, "sent": 1, "accepted": 0, "listed": 4, "closed": 0, "open": 3,
        });
        let line = json!({
            "projectId": other, "name": "Harbor Cafe", "domain": "harbor-cafe.example.com", "entries": entries,
            "campaign": null,
        });
        let is_overview = seen.method == "GET" && seen.path == "/v1/submissions/overview";
        is_overview.then(|| Reply::json(200, &json!([line])))
    });
    let pinler = Pinler::signed_in(&server.address);
    let answer = pinler.run(&["submit", "copy-campaign", other, "--json"]);
    assert_eq!(answer.code, 0, "{}", answer.all());
    assert_eq!(answer.json()["copies"][0]["proposed"], 3);
    let sent = server.seen().into_iter().find(|seen| seen.path == copies);
    let body = sent.and_then(|seen| seen.body);
    assert_eq!(body, Some(json!({ "projectIds": [other] })));
    let overview = pinler.run(&["submit", "overview", "--json"]);
    assert_eq!(overview.code, 0, "{}", overview.all());
    assert_eq!(overview.json()[0]["entries"]["listed"], 4);
}

#[test]
fn the_journalists_of_an_article_are_read_with_press_journalists() {
    let journalists = format!("/v1/projects/{PROJECT}/journalists");
    let asked = journalists.clone();
    // The operation is new, so the stand-in serves the document of the new server.
    let server = StandIn::start(move |seen| {
        if seen.method == "GET" && seen.path == "/openapi.yaml" {
            let document = include_str!("../../../../contracts/openapi/pinler-api.v1.json");
            return Some(Reply::text(200, "application/yaml", document));
        }
        let article = json!({
            "url": "https://daily.test/tech/example", "headline": "Cafes read their hours", "publishedAt": "2026-12-14",
        });
        let journalist = json!({
            "name": "Dana Ortiz", "site": "daily.test", "authorUrl": "https://daily.test/authors/dana-ortiz",
            "articles": [article],
        });
        let answer = json!({ "journalists": [journalist], "unread": [] });
        let is_find = seen.method == "POST" && seen.path == asked;
        is_find.then(|| Reply::json(200, &answer))
    });
    let pinler = Pinler::signed_in(&server.address);
    let found = pinler.run(&[
        "press",
        "journalists",
        "https://daily.test/tech/example",
        "--json",
    ]);
    assert_eq!(found.code, 0, "{}", found.all());
    assert_eq!(found.json()["journalists"][0]["name"], "Dana Ortiz");
    let sent = server
        .seen()
        .into_iter()
        .find(|seen| seen.path == journalists);
    let body = sent.and_then(|seen| seen.body);
    assert_eq!(
        body,
        Some(json!({ "urls": ["https://daily.test/tech/example"] }))
    );
}

#[test]
fn the_plan_of_articles_is_kept_and_decided_by_the_content_verbs() {
    let content = format!("/v1/projects/{PROJECT}/content");
    let asked = content.clone();
    let server = StandIn::start(move |seen| {
        let place = seen.path.strip_prefix(&asked)?;
        let answer = match (seen.method.as_str(), place) {
            ("PUT", "/settings") => json!({ "revision": 1, "avoid": ["medical advice"] }),
            ("POST", "/suggestions") => json!({
                "inserted": [{ "id": "h1", "headline": "How to reduce no-shows", "state": "suggested" }],
                "summary": { "inserted": 1, "available": 1, "refused": 0, "runs": 1 },
            }),
            ("POST", "/headlines/h1/schedule") => json!({ "id": "h1", "state": "scheduled" }),
            ("POST", "/headlines/h2/decline") => json!({ "id": "h2", "state": "declined" }),
            _ => return None,
        };
        Some(Reply::json(200, &answer))
    });
    let pinler = Pinler::signed_in(&server.address);
    let done = |arguments: &[&str]| {
        let words = [&["content"], arguments, &["--json"]].concat();
        let done = pinler.run(&words);
        assert_eq!(done.code, 0, "{}", done.all());
        done.json()
    };
    let saved = done(&["save-settings", "--avoid", "medical advice"]);
    assert_eq!(saved["revision"], 1);
    let suggested = done(&["suggest", "--limit", "5"]);
    assert_eq!(suggested["inserted"][0]["id"], "h1");
    assert_eq!(done(&["schedule", "h1"])["state"], "scheduled");
    assert_eq!(done(&["decline", "h2"])["state"], "declined");
    let bodies: Vec<_> = server
        .seen()
        .into_iter()
        .filter(|seen| seen.path.starts_with(&content))
        .filter_map(|seen| seen.body)
        .collect();
    let expected = [
        json!({ "avoid": ["medical advice"] }),
        json!({ "limit": 5 }),
    ];
    assert_eq!(bodies[..2], expected);
}

#[test]
fn an_article_is_approved_with_the_hash_of_the_version_that_was_read() {
    let approve = format!("/v1/projects/{PROJECT}/content/articles/a1/approve");
    let asked = approve.clone();
    let hash = "a".repeat(64);
    let read_hash = hash.clone();
    let server = StandIn::start(move |seen| {
        let article = json!({ "id": "a1", "state": "approved", "contentHash": hash });
        let is_yes = seen.method == "POST" && seen.path == asked;
        is_yes.then(|| Reply::json(200, &article))
    });
    let pinler = Pinler::signed_in(&server.address);
    let bare = pinler.run(&["content", "approve", "--json"]);
    assert_ne!(bare.code, 0, "{}", bare.all());
    let approved = pinler.run(&["content", "approve", &read_hash, "a1", "--json"]);
    assert_eq!(approved.code, 0, "{}", approved.all());
    assert_eq!(approved.json()["state"], "approved");
    let seen = server.seen();
    let sent: Vec<_> = seen.iter().filter(|seen| seen.path == approve).collect();
    assert_eq!(sent.len(), 1, "nothing is approved without the hash");
    assert_eq!(sent[0].body, Some(json!({ "contentHash": read_hash })));
}

#[test]
fn a_webhook_is_added_with_its_address_turned_off_and_its_event_sent_again() {
    let content = format!("/v1/projects/{PROJECT}/content");
    let asked = content.clone();
    let url = "https://example.com/hooks/pinler";
    let server = StandIn::start(move |seen| {
        let answer = match (seen.method.as_str(), seen.path.strip_prefix(&asked)?) {
            ("POST", "/webhooks") => {
                json!({ "id": "w1", "url": url, "secret": "whsec_shown-once" })
            }
            ("PATCH", "/webhooks/w1") => json!({ "id": "w1", "enabled": false }),
            ("GET", "/webhooks/w1/deliveries") => json!([{ "id": "d1", "state": "failed" }]),
            ("POST", "/deliveries/d1/retry") => json!({ "id": "d1", "state": "queued" }),
            _ => return None,
        };
        Some(Reply::json(200, &answer))
    });
    let pinler = Pinler::signed_in(&server.address);
    let done = |arguments: &[&str]| {
        let words = [&["content"], arguments, &["--json"]].concat();
        let done = pinler.run(&words);
        assert_eq!(done.code, 0, "{}", done.all());
        done.json()
    };
    let added = done(&["add-webhook", url]);
    assert_eq!(
        added["secret"], "whsec_shown-once",
        "the one time it is shown"
    );
    let off = done(&["change-webhook", "w1", "--enabled", "false"]);
    assert_eq!(off["enabled"], false);
    assert_eq!(done(&["deliveries", "w1"])[0]["state"], "failed");
    assert_eq!(done(&["resend", "d1"])["state"], "queued");
    let bodies: Vec<_> = server
        .seen()
        .into_iter()
        .filter_map(|seen| seen.body)
        .collect();
    let expected = [json!({ "url": url }), json!({ "enabled": false })];
    assert_eq!(bodies[..2], expected);
}

#[test]
fn an_article_is_published_with_the_hash_that_was_read_and_read_as_the_site_reads_it() {
    let content = format!("/v1/projects/{PROJECT}/content");
    let asked = content.clone();
    let address = "https://example.com/blog/{slug}";
    let server = StandIn::start(move |seen| {
        let answer = match (seen.method.as_str(), seen.path.strip_prefix(&asked)?) {
            ("PATCH", "/site") => json!({ "articleAddress": address, "indexNow": false }),
            ("POST", "/articles/a1/publish") => json!({ "id": "a1", "publishedRevision": 2 }),
            ("GET", "/published/salon-no-shows") => {
                json!({ "slug": "salon-no-shows", "html": "<p>Hello.</p>" })
            }
            ("POST", "/articles/a1/unpublish") => json!({ "id": "a1", "publishedRevision": null }),
            _ => return None,
        };
        Some(Reply::json(200, &answer))
    });
    let pinler = Pinler::signed_in(&server.address);
    let done = |arguments: &[&str]| {
        let words = [&["content"], arguments, &["--json"]].concat();
        let done = pinler.run(&words);
        assert_eq!(done.code, 0, "{}", done.all());
        done.json()
    };
    let hash = "a".repeat(64);
    let site = done(&["save-site", "--article-address", address]);
    assert_eq!(site["articleAddress"], address);
    assert_eq!(
        done(&["publish", &hash, "a1", "--yes"])["publishedRevision"],
        2
    );
    assert_eq!(done(&["read", "salon-no-shows"])["html"], "<p>Hello.</p>");
    assert!(done(&["unpublish", "a1", "--yes"])["publishedRevision"].is_null());
    let bodies: Vec<_> = server
        .seen()
        .into_iter()
        .filter_map(|seen| seen.body)
        .collect();
    let expected = [
        json!({ "articleAddress": address }),
        json!({ "contentHash": hash }),
    ];
    assert_eq!(bodies[..2], expected);
}

#[test]
fn a_press_release_is_started_and_its_text_exported_by_the_press_verbs() {
    let releases = format!("/v1/projects/{PROJECT}/press-releases");
    let server = StandIn::start(move |seen| {
        let is_start = seen.method == "POST" && seen.path == releases;
        let is_export = seen.method == "GET" && seen.path == format!("{releases}/r1/export");
        if is_start {
            return Some(Reply::json(
                201,
                &json!({ "id": "r1", "state": "draft", "kind": "launch" }),
            ));
        }
        let text = json!({ "format": "text", "approved": false, "contentHash": "h1", "content": "Example opens in Lyon" });
        is_export.then(|| Reply::json(200, &text))
    });
    let pinler = Pinler::signed_in(&server.address);
    let listed = pinler.run(&["press", "--json"]).json();
    let names: Vec<&str> = listed
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| one["command"].as_str())
        .collect();
    assert!(
        names.contains(&"press start") && names.contains(&"press export"),
        "{names:?}"
    );
    let started = pinler.run(&["press", "start", "launch", "--json"]);
    assert_eq!(started.code, 0, "{}", started.all());
    assert_eq!(started.json()["id"], "r1");
    let exported = pinler.run(&["press", "export", "r1", "--format", "text", "--json"]);
    assert_eq!(exported.code, 0, "{}", exported.all());
    assert_eq!(exported.json()["content"], "Example opens in Lyon");
    let seen = server.seen();
    let start = seen
        .iter()
        .find(|one| one.method == "POST")
        .expect("a start");
    assert_eq!(start.body, Some(json!({ "kind": "launch" })));
    let export = seen
        .iter()
        .find(|one| one.path.ends_with("/export"))
        .expect("an export");
    assert_eq!(export.query.get("format").map(String::as_str), Some("text"));
}
