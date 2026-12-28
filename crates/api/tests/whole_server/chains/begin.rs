// SPDX-License-Identifier: Apache-2.0
//! What a person does in each module that leaves a job which goes on by itself.

use std::collections::HashMap;

use axum::http::Method;
use serde_json::{Value, json};

use super::product::Watched;
use crate::server::Pages;

/// The site of the product, with the badge a directory asks for.
const HOME: &str = "https://example.com/";
const HOME_PAGE: &str = r#"<html lang="en"><head><title>Slotwise</title></head><body><h1>Slotwise</h1><p>Booking for small salons.</p><a href="https://badges.example.net/tools/slotwise">Listed on Badge Directory</a></body></html>"#;
/// The page the directory gave the product.
const LISTING: &str = "https://badges.example.net/tools/slotwise";
const LISTING_PAGE: &str = r#"<html lang="en"><head><title>Slotwise</title></head><body><h1>Slotwise</h1><a href="https://example.com/">Slotwise</a></body></html>"#;
/// An article that agreed to name the product, and does not yet.
const ARTICLE: &str = "https://blog.example.org/best-booking";
const ARTICLE_PAGE: &str = r#"<html lang="en"><head><title>The 9 best salon booking apps</title></head><body><article><p>We tested each app with a small salon team of four people.</p><p><a href="https://rival.example/">Rival</a> came first.</p></article></body></html>"#;
const PITCH: &str = "Hi Dana,\n\nYou wrote \"We tested each app with a small salon team\" and Slotwise was built for that team: https://example.com/\n\nWould you add it to the list?";

const SITE: &str = include_str!("../../../../contracts/site-source/fixtures/site.json");
/// The directory that asks for a badge.
const DIRECTORY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../modules/submissions/tests/link-back/badge-directory.json"
);

/// A server with the pages, the source and the directory these steps need. The source checks two pages a day, so pages
/// wait.
pub(super) async fn server() -> Watched {
    let mut site: Value = serde_json::from_str(SITE).expect("the made-up site");
    site["description"]["keeps_days"] = json!(10);
    site["description"]["inspections_per_day"] = json!(2);
    let pages = [
        (HOME, HOME_PAGE),
        (LISTING, LISTING_PAGE),
        (ARTICLE, ARTICLE_PAGE),
    ];
    let files = ("PINLER_DESTINATION_FILES", DIRECTORY);
    Watched::start(Pages(HashMap::from(pages)), &site.to_string(), &[files]).await
}

/// One project, and the requests about it.
struct Project<'a> {
    server: &'a Watched,
    path: String,
}

impl Project<'_> {
    async fn done(&self, method: Method, path: &str, body: Value) -> Value {
        let path = format!("{}/{path}", self.path);
        self.server.done(method, &path, Some(body)).await
    }

    async fn post(&self, path: &str, body: Value) -> Value {
        self.done(Method::POST, path, body).await
    }

    async fn put(&self, path: &str, body: Value) -> Value {
        self.done(Method::PUT, path, body).await
    }

    async fn get(&self, path: &str) -> Value {
        let path = format!("{}/{path}", self.path);
        self.server.done(Method::GET, &path, None).await
    }

    /// Changes a record, naming the revision it has now.
    async fn change(&self, path: &str, mut change: Value) -> Value {
        change["revision"] = self.get(path).await["revision"].clone();
        self.done(Method::PATCH, path, change).await
    }
}

/// The id of a record.
fn id_of(record: &Value) -> &str {
    let id = record["id"].as_str();
    id.unwrap_or_else(|| panic!("a record without an id: {record}"))
}

/// Sets up a project whose every module has work that goes on by itself.
pub(super) async fn begin(server: &Watched) {
    let product = json!({ "name": "Slotwise", "domain": "example.com" });
    let made = server
        .done(Method::POST, "/v1/projects", Some(product))
        .await;
    let project = Project {
        server,
        path: format!("/v1/projects/{}", id_of(&made)),
    };
    list_the_product(&project).await;
    agree_on_a_mention(&project).await;
    connect_the_site(&project).await;
    track_the_answers(&project).await;
    measure_every_day(&project).await;
}

/// A listing whose page and badge are read again, and the weekly look for new destinations.
async fn list_the_product(project: &Project<'_>) {
    let profile = json!({
        "name": "Slotwise",
        "kind": "mcp-server",
        "summary": "The bookings of a small salon in any MCP client.",
        "description": "Slotwise takes bookings and deposits for small salons, and an agent can read them.",
        "websiteUrl": HOME,
        "pricing": "freemium",
        "openSource": false,
        "categories": ["booking"],
    });
    project.put("profile", profile).await;
    let destination = json!({ "destinationId": "directory:badge" });
    let entry = project.post("submissions", destination).await;
    let path = format!("submissions/{}", id_of(&entry));
    let version = json!({ "contentHash": entry["contentHash"] });
    project.post(&format!("{path}/approve"), version).await;
    let sent = json!({ "url": LISTING });
    project.post(&format!("{path}/result"), sent).await;
    let badge = project.post(&format!("{path}/link-back"), json!({})).await;
    assert_eq!(badge["state"], "found", "{badge}");
}

/// A thread with a page that is read once a day.
async fn agree_on_a_mention(project: &Project<'_>) {
    let addresses = json!({ "addresses": [ARTICLE] });
    project.post("prospects/import", addresses).await;
    let listed = project.get("prospects").await;
    let prospect = id_of(&listed["prospects"][0]).to_owned();
    let page = format!("prospects/{prospect}");
    let read = project.post(&format!("{page}/check"), json!({})).await;
    assert_eq!(read["reading"]["state"], "found", "{read}");
    let chosen = json!({ "state": "shortlisted" });
    project.done(Method::PATCH, &page, chosen).await;
    let sender = json!({
        "name": "Marie Laurent",
        "company": "Slotwise",
        "postalAddress": "1 Example Street, Springfield",
        "optOut": "If you would rather not hear from me about this, reply and I will not write again.",
    });
    project.put("outreach/sender", sender).await;

    let to = json!({
        "prospectId": prospect,
        "recipient": "dana@blog.example.org",
        "recipientName": "Dana",
    });
    let pitch = project.post("pitches", to).await;
    let pitch = format!("pitches/{}", id_of(&pitch));
    let text = json!({ "subject": "A tenth app for your list", "body": PITCH });
    let written = project.change(&pitch, text).await;
    let version = json!({ "contentHash": written["contentHash"] });
    project.post(&format!("{pitch}/approve"), version).await;
    let sent = json!({ "contentHash": written["contentHash"], "via": "mail-app" });
    let sent = project.post(&format!("{pitch}/sent"), sent).await;
    let thread = sent["threadId"].as_str().expect("its thread");
    let agreed = json!({ "state": "agreed", "placementUrl": ARTICLE });
    project.change(&format!("outreach/{thread}"), agreed).await;
}

/// A source that is read every day, with more pages to check than a day allows.
async fn connect_the_site(project: &Project<'_>) {
    let property = json!({ "property": "sc-domain:example.com" });
    let source = "site-data/connections/ever.site-source.fake";
    project.put(source, property).await;
    let pages: Vec<String> = (1..=60)
        .map(|number| format!("https://example.com/guides/{number}"))
        .collect();
    let asked = json!({ "addresses": pages });
    project.post("site-data/index/inspections", asked).await;
}

/// A question asked every day, whose old answers are looked after every day.
async fn track_the_answers(project: &Project<'_>) {
    let brand = json!({ "name": "Slotwise", "website": HOME, "judgeMode": "names" });
    project.put("visibility/brand", brand).await;
    let prompt = json!({ "text": "What is the best salon booking app?" });
    project.post("visibility/prompts", prompt).await;
    let engine = json!({ "plugin": "ever.answer.fake", "route": "fake-model", "samplesPerDay": 1 });
    let engines = json!({ "engines": [engine] });
    project.put("visibility/engines", engines).await;
}

/// A measurement on a schedule.
async fn measure_every_day(project: &Project<'_>) {
    let schedule = json!({
        "providerId": "metered-sample",
        "capability": "measure",
        "input": { "samples": 1, "term": "salon booking" },
        "intervalMinutes": 1440,
    });
    project.post("schedules", schedule).await;
}
