// SPDX-License-Identifier: Apache-2.0
//! The badge or link back a destination wants: read on the product's own page when a person asks, then every day while
//! it is there, and told once when it goes away.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_core::principal::Workspace;
use ever_pinler_jobs::{Job, JobHandler as _};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use super::check::{Sent, research};
use super::{Server, Setup, built, the_profile};
use crate::SubmissionsModule;
use crate::catalogue::DESTINATION_FILES;
use crate::link_back::{
    CheckLinkBack, ELSEWHERE, LinkBack, NO_WEBSITE, NOT_ASKED, Shown, keep_daily, watched,
};
use crate::tables::kinds::State as EntryState;

/// A directory that wants its badge on the home page for its free route.
pub(super) const BADGES: &str = "directory:badge";
const HOME: &str = "https://pg-bridge.example.com/";
const PARTNERS: &str = "https://pg-bridge.example.com/partners";
const BADGE: &str = "https://badges.example.net/tools/pg-bridge?ref=badge";

pub(super) fn badge_directory() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/link-back/badge-directory.json"
    )
    .to_owned()
}

/// The home page of the product: with the badge twice, then out of order once, with the badge again, then without it.
fn home_page() -> Recorded {
    let html = json!({ "content-type": "text/html" });
    let with = format!(
        "<html><body><a href=\"https://github.com/example-org\">Code</a><a rel=\"nofollow\" href=\"{BADGE}\"><img src=\"badge.svg\"></a></body></html>"
    );
    let with = json!({ "status": 200, "headers": html, "text": with });
    let without =
        json!({ "status": 200, "headers": html, "text": "<html><body>Pg Bridge</body></html>" });
    let exchanges = json!({ "exchanges": [
        { "name": "with", "request": { "url": HOME }, "answer": with, "times": 2 },
        { "name": "broken", "after": "with", "request": { "url": HOME }, "answer": { "status": 503, "text": "" }, "times": 1 },
        { "name": "back", "after": "broken", "request": { "url": HOME }, "answer": with, "times": 1 },
        { "name": "without", "after": "back", "request": { "url": HOME }, "answer": without },
    ]});
    Recorded::from_files(&[&exchanges.to_string()])
}

/// Two pages of the product, both with the badge.
fn two_pages() -> Recorded {
    let html = json!({ "content-type": "text/html" });
    let with = format!("<html><body><a href=\"{BADGE}\">Badge</a></body></html>");
    let with = json!({ "status": 200, "headers": html, "text": with });
    let exchanges = json!({ "exchanges": [
        { "name": "home", "request": { "url": HOME }, "answer": with },
        { "name": "partners", "request": { "url": PARTNERS }, "answer": with },
    ]});
    Recorded::from_files(&[&exchanges.to_string()])
}

impl Server {
    /// The queued readings of pages, the oldest first.
    fn readings(&self) -> Vec<Job> {
        let jobs = self.host.jobs().into_iter();
        jobs.filter(|job| job.kind.as_str() == "check-link-back")
            .collect()
    }

    /// The next day, with the reading the worker runs then.
    async fn next_day(&self) {
        self.host.clock().advance(Duration::days(1));
        let newest = self.readings().pop().expect("a queued reading");
        let cx = self.host.context(&SubmissionsModule);
        CheckLinkBack.run(&cx, &newest).await.expect("it ran");
    }

    async fn look(&self, workspace: &Workspace, path: &str, body: Value) -> (StatusCode, Value) {
        let caller = operator_of(workspace);
        let path = format!("{path}/link-back");
        self.send(&caller, Method::POST, &path, Some(body)).await
    }

    /// The states the history of the entry keeps, the newest first.
    async fn told(&self, workspace: &Workspace, path: &str) -> Vec<String> {
        let caller = operator_of(workspace);
        let (_, entry) = self.send(&caller, Method::GET, path, None).await;
        let events = entry["events"].as_array().cloned().unwrap_or_default();
        let of_link = events
            .iter()
            .filter(|event| event["kind"] == "link-back")
            .filter_map(|event| event["detail"]["reason"].as_str());
        of_link.map(str::to_owned).collect()
    }
}

fn listed(destination: &str) -> Sent<'_> {
    Sent {
        destination,
        state: EntryState::Listed,
        change: json!({ "form": { "url": "https://badges.example.net/submit" } }),
        receipt: (
            "listing",
            "https://badges.example.net/tools/pg-bridge",
            None,
        ),
    }
}

#[tokio::test]
async fn a_badge_is_read_when_asked_and_every_day_until_it_goes_away() {
    let [acme, _] = two_workspaces();
    let kept = research(&acme);
    let server = built(Setup {
        outbound: Some(Arc::new(home_page())),
        research: Some(kept.clone()),
        settings: vec![(DESTINATION_FILES, badge_directory())],
        ..Setup::default()
    })
    .await;
    let project = server.project(&acme);
    let id = server.sent(&acme, project, listed(BADGES)).await;
    let path = format!("/v1/projects/{}/submissions/{id}", project.uuid());

    let (status, found) = server.look(&acme, &path, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    let link = json!({ "href": BADGE, "rel": ["nofollow"] });
    assert_eq!(found["state"], "found");
    assert_eq!(found["link"], link);
    assert_eq!(found["url"], "https://pg-bridge.example.com");
    assert_eq!(found["checkedAt"], "2026-03-02T09:00:00.000Z");
    server.look(&acme, &path, json!({})).await;
    assert_eq!(server.told(&acme, &path).await, ["found"], "no news twice");
    assert_eq!(server.readings().len(), 1, "one reading a day");

    server.next_day().await;
    assert_eq!(
        server.told(&acme, &path).await,
        ["found"],
        "a page that could not be read says nothing about the badge"
    );
    server.next_day().await;
    server.next_day().await;
    assert_eq!(server.told(&acme, &path).await, ["missing", "found"]);
    let records = kept.asked();
    assert_eq!(records.len(), 1, "{records:?}");
    let record = records.first().and_then(|one| one.strip_prefix("record "));
    let record: Value = serde_json::from_str(record.unwrap_or_default()).expect("a record");
    assert_eq!(record["trigger"], "link-back-missing");
    assert_eq!(record["series_key"], format!("link-back:{id}"));
    assert_eq!(record["observations"][0]["label"], "Badge Directory");
    let before = server.readings().len();
    server.next_day().await;
    assert_eq!(server.readings().len(), before, "nothing left to watch");
}

#[tokio::test]
async fn a_page_the_person_names_while_the_old_one_is_read_stays_the_newest() {
    let [acme, _] = two_workspaces();
    let kept = research(&acme);
    let server = built(Setup {
        outbound: Some(Arc::new(two_pages())),
        research: Some(kept.clone()),
        settings: vec![(DESTINATION_FILES, badge_directory())],
        ..Setup::default()
    })
    .await;
    let project = server.project(&acme);
    let id = server.sent(&acme, project, listed(BADGES)).await;
    let path = format!("/v1/projects/{}/submissions/{id}", project.uuid());
    server.look(&acme, &path, json!({})).await;
    let job = server.readings().pop().expect("a queued reading");
    let cx = server.host.context(&SubmissionsModule);
    let scope = job.scope().expect("a workspace");
    let about = job.record().expect("an entry");
    let old = watched(&cx, &scope, about).await.expect("read");
    let old = old.expect("a watched entry");

    let other = json!({ "url": PARTNERS });
    let (status, found) = server.look(&acme, &path, other).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found["state"], "found");
    let read = LinkBack {
        url: HOME.to_owned(),
        shown: Shown::Missing,
        link: None,
    };
    let workspace = cx.workspaces().get(scope.workspace()).await.expect("read");
    let workspace = workspace.expect("the workspace");
    keep_daily(&cx, &scope, &workspace, &old, &read)
        .await
        .expect("it ran");
    assert_eq!(server.told(&acme, &path).await, ["found", "found"]);
    assert!(kept.asked().is_empty(), "no alert for the page before");
}

#[tokio::test]
async fn a_link_back_is_read_only_on_the_products_own_site_and_where_it_is_asked_for() {
    let [acme, birch] = two_workspaces();
    let server = built(Setup {
        outbound: Some(Arc::new(home_page())),
        settings: vec![(DESTINATION_FILES, badge_directory())],
        ..Setup::default()
    })
    .await;
    let project = server.project(&acme);
    let id = server.sent(&acme, project, listed(BADGES)).await;
    let path = format!("/v1/projects/{}/submissions/{id}", project.uuid());
    let elsewhere = json!({ "url": "https://badges.example.net/tools/pg-bridge" });
    let (status, refused) = server.look(&acme, &path, elsewhere).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(refused["message"], ELSEWHERE);
    let (status, _) = server.look(&birch, &path, json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "another workspace");

    let plain = server
        .sent(&acme, project, listed("directory:example"))
        .await;
    let plain = format!("/v1/projects/{}/submissions/{plain}", project.uuid());
    let (status, refused) = server.look(&acme, &plain, json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["message"], NOT_ASKED);

    let mut profile = the_profile();
    profile["websiteUrl"] = Value::Null;
    let caller = operator_of(&acme);
    let place = format!("/v1/projects/{}/profile", project.uuid());
    let (status, saved) = server
        .send(&caller, Method::PUT, &place, Some(profile))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (status, refused) = server.look(&acme, &path, json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["message"], NO_WEBSITE);
}
