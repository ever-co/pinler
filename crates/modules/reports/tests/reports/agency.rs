// SPDX-License-Identifier: Apache-2.0
//! The agency reports answer what the old ones answered, call by call, and a link shows its sources and nothing else.

use axum::http::StatusCode;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::Workspace;
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use crate::names::Names;
use crate::support::{Answer, Running, VISITOR_OF, start};
use crate::world::{AGENCY, NORTH, OTHER_SITE, SOUTH, site};

const RECORDED: &str = include_str!("../../../../../tests/golden/api/agency-reports.jsonl");
const UNAVAILABLE: &str = "Agency report is unavailable.";

/// The workspaces of an agency, of two clients and of a stranger, each with its project.
struct Place {
    running: Running,
    agency: Workspace,
    other: Workspace,
}

async fn place() -> Place {
    let running = start(&[]).await;
    let mut made = Vec::new();
    for name in ["agency", "north", "south", "other"] {
        let workspace = running.workspace(WorkspaceName::from_static(name));
        made.push(workspace.await);
    }
    let [agency, north, south, other] = made.try_into().expect("four workspaces");
    running.projects.add(site(AGENCY, &agency));
    running.projects.add(site(OTHER_SITE, &agency));
    running.projects.add(site(NORTH, &north));
    running.projects.add(site(SOUTH, &south));
    Place {
        running,
        agency,
        other,
    }
}

impl Place {
    async fn send(&self, who: &str, method: &str, path: &str, body: Option<Value>) -> Answer {
        let body = body.map(|body| body.to_string());
        self.running.send(who, method, path, body, None).await
    }

    /// Sends a call that has to succeed, and gives what it answers.
    async fn done(&self, who: &str, method: &str, path: &str, body: Option<Value>) -> Value {
        let answer = self.send(who, method, path, body).await;
        assert!(
            answer.status.is_success(),
            "{method} {path}: {}",
            answer.body
        );
        answer.body
    }

    /// A new report of the agency, with an invitation code.
    async fn report(&self) -> (String, String) {
        let path = format!("/v1/projects/{AGENCY}/agency-reports");
        let made = self.done(
            "agency",
            "POST",
            &path,
            Some(json!({ "title": " Clients " })),
        );
        let made = made.await;
        assert_eq!(made["title"], "Clients");
        let path = format!("{path}/{}", text(&made["id"]));
        let invitation = format!("{path}/invitation");
        let code = self.done("agency", "POST", &invitation, None).await;
        let code = text(&code["token"]);
        (path, code)
    }

    async fn approve(
        &self,
        who: &str,
        project: Uuid,
        path: &str,
        code: &str,
        label: &str,
    ) -> Answer {
        let report = path.rsplit('/').next().expect("an id");
        let yes = json!({
            "reportId": report,
            "dataset": "answer-citation-evidence",
            "token": code,
            "label": label,
        });
        let path = format!("/v1/projects/{project}/agency-approvals");
        self.send(who, "POST", &path, Some(yes)).await
    }

    /// A new link to these approvals of a report.
    async fn share(&self, path: &str, approvals: &[&str]) -> String {
        let body = json!({ "approvalIds": approvals, "hours": 24 });
        let share = format!("{path}/share");
        let issued = self.done("agency", "POST", &share, Some(body)).await;
        text(&issued["token"])
    }

    /// What the holder of a link reads of a report.
    async fn opened(&self, report: &str, token: &str) -> Answer {
        let path = format!("/v1/shared/agency-reports/{report}");
        self.send(&format!("Bearer {token}"), "GET", &path, None)
            .await
    }
}

fn text(value: &Value) -> String {
    value.as_str().expect("a text").to_owned()
}

fn id_of(path: &str) -> &str {
    path.rsplit('/').next().expect("an id")
}

/// The sender of a recorded call. A key names its workspace, and a token goes as it is.
fn sender(names: &Names, sent: Option<&str>) -> Option<String> {
    let sent = sent?;
    let key = sent.strip_prefix("Bearer <key:");
    let key = key.and_then(|key| key.strip_suffix('>'));
    Some(key.map_or_else(|| names.here(sent), str::to_owned))
}

#[tokio::test]
async fn the_routes_answer_every_recorded_call() {
    let place = place().await;
    let mut names = Names::default();
    names.give("<id:1>", AGENCY.to_string());
    names.give("<id:2>", NORTH.to_string());
    names.give("<id:3>", SOUTH.to_string());
    names.give("<id:8>", Uuid::from_u128(0x808).to_string());
    names.give("<id:10>", Uuid::from_u128(0x1010).to_string());
    let mut asked = 0;
    for (at, line) in RECORDED.lines().enumerate() {
        let recorded: Value = serde_json::from_str(line).expect("a recorded call");
        let request = &recorded["request"];
        let old_path = request["path"].as_str().expect("a path");
        // What the old server did between two calls of the recording, by the number of the call that follows.
        match at + 1 {
            42 => place.running.projects.add(site(SOUTH, &place.other)),
            46 => place.running.clock.advance(Duration::hours(25)),
            51 => place.running.projects.add(site(AGENCY, &place.other)),
            _ => {}
        }
        if !old_path.contains("agency") {
            continue;
        }
        asked += 1;
        let method = request["method"].as_str().expect("a method");
        let mut path = names.here(old_path);
        if let Some(query) = request["query"].as_str() {
            path = format!("{path}?{query}");
        }
        let body = request["body"]
            .get("json")
            .map(|body| names.here(&body.to_string()));
        let who = sender(&names, request["headers"]["authorization"].as_str());
        let who = who.as_deref().unwrap_or_default();
        let answer = place.running.send(who, method, &path, body, None).await;
        let old = &recorded["answer"];
        let call = format!("call {}: {method} {old_path}", at + 1);
        assert_eq!(
            answer.status.as_u16(),
            old["status"],
            "{call}: {}",
            answer.body
        );
        assert_eq!(
            answer.cache.as_deref(),
            old["headers"]["cache-control"].as_str(),
            "{call}"
        );
        let old = &old["body"]["json"];
        if answer.status.is_success() {
            names.compare(&answer.body, old, &call);
            continue;
        }
        // A text that is no token at all had a sentence of its own. Now every link that opens nothing reads alike.
        let old = match &old["message"] {
            Value::String(old) if old == "Shared report is unavailable." => json!(UNAVAILABLE),
            Value::Array(all) => all[0].clone(),
            old => old.clone(),
        };
        assert_eq!(answer.body["message"], old, "{call}");
    }
    assert_eq!(asked, 42);
}

#[tokio::test]
async fn every_link_that_opens_nothing_reads_the_same() {
    let place = place().await;
    let (path, code) = place.report().await;
    let (another, _) = place.report().await;
    let approved = place.approve("north", NORTH, &path, &code, "North").await;
    let approval = text(&approved.body["approvalId"]);
    let report = id_of(&path);
    let replaced = place.share(&path, &[&approval]).await;
    let current = place.share(&path, &[&approval]).await;
    assert_eq!(place.opened(report, &current).await.status, StatusCode::OK);

    let unknown = format!("pshr_{}", "a".repeat(43));
    let mut refused = Vec::new();
    for (what, report, token) in [
        ("no token", report, ""),
        ("no token at all", report, "anything"),
        ("a wrong token", report, unknown.as_str()),
        ("the code of an invitation", report, code.as_str()),
        ("a replaced link", report, replaced.as_str()),
        (
            "the link of another report",
            id_of(&another),
            current.as_str(),
        ),
        ("an address without an id", "clients", current.as_str()),
    ] {
        refused.push((what, place.opened(report, token).await));
    }
    place.running.clock.advance(Duration::hours(24));
    refused.push(("an ended link", place.opened(report, &current).await));
    let withdrawn = place.share(&path, &[&approval]).await;
    let share = format!("{path}/share");
    place.done("agency", "DELETE", &share, None).await;
    refused.push(("a withdrawn link", place.opened(report, &withdrawn).await));
    let moved = place.share(&path, &[&approval]).await;
    place.running.projects.add(site(AGENCY, &place.other));
    refused.push((
        "a report whose project went",
        place.opened(report, &moved).await,
    ));

    for (what, answer) in &refused {
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{what}");
        assert_eq!(answer.body["message"], UNAVAILABLE, "{what}");
        assert_eq!(answer.body, refused[0].1.body, "{what}");
        assert_eq!(answer.cache.as_deref(), Some("private, no-store"), "{what}");
    }
}

#[tokio::test]
async fn a_visitor_reads_and_signs_up_to_share() {
    let place = place().await;
    let (path, _) = place.report().await;
    let visitor = format!("{VISITOR_OF}agency");
    let reports = format!("/v1/projects/{AGENCY}/agency-reports");
    let approvals = format!("/v1/projects/{AGENCY}/agency-approvals");
    for path in [
        &reports,
        &format!("{path}/sources"),
        &format!("{path}/summary"),
        &approvals,
    ] {
        place.done(&visitor, "GET", path, None).await;
    }

    let preview = format!("/v1/projects/{AGENCY}/agency-invitations/preview");
    let any = Uuid::from_u128(5);
    for (method, path) in [
        ("POST", reports),
        ("POST", format!("{path}/invitation")),
        ("DELETE", format!("{path}/invitation")),
        ("POST", format!("{path}/share")),
        ("DELETE", format!("{path}/share")),
        ("POST", preview),
        ("POST", approvals.clone()),
        ("DELETE", format!("{approvals}/{any}")),
    ] {
        let refused = place.send(&visitor, method, &path, None).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{method} {path}");
        let sentence = "Sign up to share agency reports.";
        assert_eq!(refused.body["message"], sentence, "{method} {path}");
    }
}

/// The key of the operator alone is the word of nobody, and the refusal says where somebody gives theirs.
#[tokio::test]
async fn a_program_shares_nothing_and_reads_where_a_person_does_it() {
    let place = place().await;
    let (report, code) = place.report().await;
    let yes = json!({
        "reportId": id_of(&report),
        "dataset": "answer-citation-evidence",
        "token": code,
        "label": "North",
    });
    let approvals = format!("/v1/projects/{NORTH}/agency-approvals");
    let link = json!({ "approvalIds": [Uuid::from_u128(5)], "hours": 24 });
    for (who, project, path, body) in [
        ("north", NORTH, approvals.clone(), yes),
        ("agency", AGENCY, format!("{report}/share"), link),
    ] {
        let refused = place.running.post_as_program(who, &path, &body).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(refused.body["code"], "needs_person", "{path}");
        assert_eq!(refused.body["message"], "A person approves this.");
        let page = format!("/projects/{project}/agency-reports");
        assert_eq!(refused.body["approveAt"], page);
    }
    let shared = place.done("north", "GET", &approvals, None).await;
    assert_eq!(shared, json!([]), "nothing was kept");
}

#[tokio::test]
async fn a_link_shows_the_counts_of_its_sources_and_nothing_else() {
    let place = place().await;
    let (path, code) = place.report().await;
    // Another site of the agency has answers too, and nobody approved it.
    let north = place.approve("north", NORTH, &path, &code, "North").await;
    let south = place.approve("south", SOUTH, &path, &code, "South").await;
    assert_eq!(south.status, StatusCode::CREATED, "{}", south.body);
    let token = place
        .share(&path, &[&text(&north.body["approvalId"])])
        .await;
    let counts = json!({
        "competing-no-owned": 1,
        "owned-cited": 0,
        "other-sources": 0,
        "empty-list": 0,
        "partial-list": 0,
        "missing-list": 0,
        "unattributed": 0,
        "no-answer": 0,
    });
    // The whole answer: no price, no connection, no question, and neither the other source nor the other site.
    let shown = json!({
        "version": 1,
        "title": "Clients",
        "dataset": "answer-citation-evidence",
        "totalSources": 1,
        "limit": 50,
        "offset": 0,
        "coverage": counts,
        "sources": [{ "label": "North", "coverage": counts }],
    });
    let opened = place.opened(id_of(&path), &token).await;
    assert_eq!((opened.status, &opened.body), (StatusCode::OK, &shown));

    // The token opens this one address. No route of the workspace takes it.
    let sender = format!("Bearer {token}");
    for path in [
        format!("{path}/summary"),
        format!("{path}/sources"),
        format!("/v1/projects/{AGENCY}/agency-reports"),
        format!("/v1/projects/{OTHER_SITE}/reports"),
    ] {
        let refused = place.send(&sender, "GET", &path, None).await;
        assert_eq!(refused.status, StatusCode::UNAUTHORIZED, "{path}");
    }
}

#[tokio::test]
async fn an_approval_keeps_its_label_until_it_is_withdrawn() {
    let place = place().await;
    let (path, code) = place.report().await;
    let first = place.approve("north", NORTH, &path, &code, " North ").await;
    assert_eq!(first.body["label"], "North");
    let again = place.approve("north", NORTH, &path, &code, "North").await;
    assert_eq!(
        (again.status, &again.body),
        (StatusCode::CREATED, &first.body)
    );
    let other = place
        .approve("north", NORTH, &path, &code, "The north")
        .await;
    assert_eq!(
        (other.status, &other.body["message"]),
        (
            StatusCode::CONFLICT,
            &json!("Revoke the current approval before changing its shared label.")
        )
    );

    let approvals = format!("/v1/projects/{NORTH}/agency-approvals");
    let given = place.done("north", "GET", &approvals, None).await;
    assert_eq!(given[0]["reportTitle"], "Clients");
    assert_eq!(given[0]["reportId"], id_of(&path));
    // One approval is found by its id, whatever page it is on.
    let approval = text(&first.body["approvalId"]);
    let by_id = format!("{approvals}?limit=1&offset=5&approvalId={approval}");
    assert_eq!(place.done("north", "GET", &by_id, None).await, given);
    let by_other = format!("{approvals}?approvalId={}", Uuid::from_u128(1));
    let none = place.done("north", "GET", &by_other, None).await;
    assert_eq!(none, json!([]));
    let by_word = format!("{approvals}?approvalId=first");
    let refused = place.send("north", "GET", &by_word, None).await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    let one = format!("{approvals}/{approval}");
    for _ in 0..2 {
        let withdrawn = place.done("north", "DELETE", &one, None).await;
        assert_eq!(withdrawn, json!({ "revoked": true }));
    }
    assert_eq!(
        place.done("north", "GET", &approvals, None).await,
        json!([])
    );
    let sources = format!("{path}/sources");
    let listed = place.done("agency", "GET", &sources, None).await;
    assert_eq!(listed, json!([]));
    let second = place
        .approve("north", NORTH, &path, &code, "The north")
        .await;
    assert_ne!(second.body["approvalId"], first.body["approvalId"]);

    let never = format!("{approvals}/{}", Uuid::from_u128(1));
    let refused = place.send("north", "DELETE", &never, None).await;
    assert_eq!(
        (refused.status, &refused.body["message"]),
        (
            StatusCode::NOT_FOUND,
            &json!("Project approval was not found.")
        )
    );
}

#[tokio::test]
async fn a_report_takes_twenty_sources_also_when_two_come_at_once() {
    let place = place().await;
    let (path, code) = place.report().await;
    let north = place
        .running
        .workspace(WorkspaceName::from_static("north"))
        .await;
    let project = |number: u128| Uuid::from_u128(0x5000 + number);
    for number in 0..22 {
        place.running.projects.add(site(project(number), &north));
    }
    for number in 0..19 {
        let label = format!("Site {number}");
        let yes = place
            .approve("north", project(number), &path, &code, &label)
            .await;
        assert_eq!(yes.status, StatusCode::CREATED, "{}", yes.body);
    }
    let (one, other) = tokio::join!(
        place.approve("north", project(19), &path, &code, "One"),
        place.approve("north", project(20), &path, &code, "Other"),
    );
    let mut statuses = [one.status, other.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT]);
    let refused = place
        .approve("north", project(21), &path, &code, "Late")
        .await;
    assert_eq!(
        (refused.status, &refused.body["message"]),
        (
            StatusCode::CONFLICT,
            &json!("This agency report already has 20 approved sources.")
        )
    );

    // A source that went to another workspace leaves its place to the next one.
    place.running.projects.add(site(project(0), &place.other));
    let next = place
        .approve("north", project(21), &path, &code, "Late")
        .await;
    assert_eq!(next.status, StatusCode::CREATED, "{}", next.body);
    let sources = format!("{path}/sources?limit=200");
    let listed = place.done("agency", "GET", &sources, None).await;
    assert_eq!(listed.as_array().map(Vec::len), Some(20));
}

#[tokio::test]
async fn a_workspace_leaves_nothing_behind_on_either_side() {
    let place = place().await;
    let (path, code) = place.report().await;
    let north = place.approve("north", NORTH, &path, &code, "North").await;
    let token = place
        .share(&path, &[&text(&north.body["approvalId"])])
        .await;
    let report = id_of(&path);

    // The agency moves with its report, its codes and what its clients approved.
    place.running.relocate(&place.agency, &place.other).await;
    place.running.projects.add(site(AGENCY, &place.other));
    let opened = place.opened(report, &token).await;
    assert_eq!(opened.body["totalSources"], 1, "{}", opened.body);
    let listed = place
        .done("other", "GET", &format!("{path}/sources"), None)
        .await;
    assert_eq!(listed[0]["label"], "North");
    let south = place.approve("south", SOUTH, &path, &code, "South").await;
    assert_eq!(south.status, StatusCode::CREATED, "{}", south.body);

    // A client that is erased takes its yes along.
    let client = place
        .running
        .workspace(WorkspaceName::from_static("north"))
        .await;
    place.running.erase(&client).await;
    assert_eq!(place.opened(report, &token).await.body["totalSources"], 0);

    // An agency that is erased leaves no report, no code, no link and no approval given to it.
    place.running.erase(&place.other).await;
    assert_eq!(
        place.opened(report, &token).await.status,
        StatusCode::NOT_FOUND
    );
    let given = format!("/v1/projects/{SOUTH}/agency-approvals");
    assert_eq!(place.done("south", "GET", &given, None).await, json!([]));
    let preview = format!("/v1/projects/{SOUTH}/agency-invitations/preview");
    let refused = place.send("south", "POST", &preview, Some(json!({ "token": code })));
    assert_eq!(refused.await.status, StatusCode::NOT_FOUND);
}
