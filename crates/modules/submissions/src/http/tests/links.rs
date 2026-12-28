// SPDX-License-Identifier: Apache-2.0
//! The read-only link to the results report and the public listing badge.

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, Response, StatusCode, header};
use ever_pinler_auth::Grants;
use ever_pinler_core::id::PersonId;
use ever_pinler_core::principal::{Caller, Person, Principal, Role, Workspace};
use ever_pinler_module_api::Module as _;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_public_links_api::{LinkAsked, LinkValue, Linked, PublicLinks};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use sea_orm::EntityTrait as _;
use serde_json::{Value, json};
use time::Duration;
use tower::ServiceExt as _;
use uuid::Uuid;

use super::check::{LIST_ID, PULL};
use super::{Server, server, the_profile};
use crate::SubmissionsModule;
use crate::links::REPORT;
use crate::tables::kinds::State as EntryState;
use crate::tables::link;

/// An answer with the headers a test reads.
struct Answer {
    status: StatusCode,
    cache: String,
    kind: String,
    text: String,
    headers: HeaderMap,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::Null)
    }
}

impl Server {
    /// Sends a request as this caller, or as nobody, and keeps the headers.
    async fn raw(
        &self,
        caller: Option<&Principal>,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Answer {
        self.answer(caller, method, path, body, false).await
    }

    /// Sends a request through the guard of the server, which decides whether this caller may call the operation.
    async fn guarded(
        &self,
        caller: Option<&Principal>,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Answer {
        self.answer(caller, method, path, body, true).await
    }

    async fn answer(
        &self,
        caller: Option<&Principal>,
        method: Method,
        path: &str,
        body: Option<Value>,
        guarded: bool,
    ) -> Answer {
        let request = Request::builder().method(method).uri(path);
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        };
        let request = request.expect("a request");
        let answer = if guarded {
            let sent =
                self.host
                    .send_guarded(&SubmissionsModule, Grants::default(), caller, request);
            sent.await
        } else {
            self.host.send(&SubmissionsModule, caller, request).await
        };
        let header_of = |name| {
            let value = answer.headers().get(name);
            value
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_owned()
        };
        let cache = header_of(header::CACHE_CONTROL);
        let kind = header_of(header::CONTENT_TYPE);
        read_answer(answer, cache, kind).await
    }

    /// Opens a page the module writes itself, as a browser or a README host asks for it: no caller, no guard.
    async fn page(&self, path: &str) -> Answer {
        let request = Request::builder().uri(path).body(Body::empty());
        let pages = SubmissionsModule.pages().into_router();
        let pages = pages.with_state(self.host.context(&SubmissionsModule));
        let answer = pages.oneshot(request.expect("a request")).await;
        let answer = answer.expect("an answer");
        let header_of = |name| {
            let value = answer.headers().get(name);
            let value = value.and_then(|value| value.to_str().ok());
            value.unwrap_or_default().to_owned()
        };
        let cache = header_of(header::CACHE_CONTROL);
        let kind = header_of(header::CONTENT_TYPE);
        read_answer(answer, cache, kind).await
    }

    /// Asks the module what a report link opens, as the guard does.
    pub(super) async fn open_link(
        &self,
        workspace: &Workspace,
        token: &str,
    ) -> Result<Linked, String> {
        let links = self.host.service::<dyn PublicLinks>(&SubmissionsModule);
        let call = self.host.context(&SubmissionsModule).call(workspace);
        let asked = LinkAsked {
            kind: REPORT,
            value: LinkValue::new(token),
        };
        let opened = links.open(&call, asked).await.expect("an answer");
        opened.map_err(|problem| problem.message)
    }

    pub(super) async fn save_profile(&self, workspace: &Workspace, project: ProjectId) {
        let path = format!("/v1/projects/{}/profile", project.uuid());
        let caller = operator_of(workspace);
        let (status, saved) = self
            .send(&caller, Method::PUT, &path, Some(the_profile()))
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
    }
}

/// A person of the workspace with this role.
pub(super) fn person_of(workspace: &Workspace, role: Role) -> Principal {
    let person = Person {
        id: PersonId(uuid::Uuid::from_u128(5)),
        own_workspace: workspace.id,
        role,
    };
    Principal {
        workspace: workspace.clone(),
        caller: Caller::Account(person),
    }
}

/// The members of a JSON object, in order.
fn members(value: &Value) -> Vec<String> {
    let mut names: Vec<String> = value
        .as_object()
        .into_iter()
        .flat_map(|object| object.keys().cloned())
        .collect();
    names.sort();
    names
}

/// Whoever holds a report link that opened this project.
fn holder(linked: Linked) -> Principal {
    Principal {
        workspace: linked.workspace,
        caller: Caller::PublicLink {
            kind: REPORT,
            record: linked.record,
        },
    }
}

/// A project of the first workspace with its profile, a listed entry and a draft, the oldest first.
struct Shared {
    acme: Workspace,
    other: Workspace,
    project: ProjectId,
    listed: Uuid,
    draft: Uuid,
}

impl Shared {
    async fn of(server: &Server) -> Self {
        let [acme, other] = two_workspaces();
        let project = server.project(&acme);
        server.save_profile(&acme, project).await;
        let listed = server
            .in_state(&acme, project, LIST_ID, EntryState::Listed)
            .await;
        let draft = server
            .in_state(&acme, project, "directory:made-up", EntryState::Draft)
            .await;
        Self {
            acme,
            other,
            project,
            listed,
            draft,
        }
    }

    fn share(&self) -> String {
        format!(
            "/v1/projects/{}/submissions/report/share",
            self.project.uuid()
        )
    }

    fn badge(&self) -> String {
        format!("/v1/projects/{}/submissions/badge", self.project.uuid())
    }

    fn shared_report(&self) -> String {
        format!("/v1/shared/submission-reports/{}", self.project.uuid())
    }
}

async fn read_answer(answer: Response<Body>, cache: String, kind: String) -> Answer {
    let status = answer.status();
    let headers = answer.headers().clone();
    let body = to_bytes(answer.into_body(), 1_000_000)
        .await
        .expect("a body");
    let text = String::from_utf8(body.to_vec()).expect("text");
    Answer {
        status,
        cache,
        kind,
        text,
        headers,
    }
}

/// The address of a public badge read.
fn public(path: &str) -> String {
    format!("/v1/shared/listing-badges/{path}")
}

const UNAVAILABLE: &str = "Shared report is unavailable.";
const NO_BADGE: &str = "Listing badge is unavailable.";

impl Server {
    /// A new report link of the project, its token.
    async fn issue(&self, shared: &Shared, body: Value) -> String {
        let caller = operator_of(&shared.acme);
        let (status, issued) = self
            .send(&caller, Method::POST, &shared.share(), Some(body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{issued}");
        issued["token"].as_str().unwrap_or_default().to_owned()
    }

    /// Whether a link is live, as the workspace reads it.
    async fn share_status(&self, shared: &Shared) -> Value {
        let caller = operator_of(&shared.acme);
        let share = shared.share();
        self.send(&caller, Method::GET, &share, None).await.1
    }

    /// A new badge of the project, its id.
    async fn enable(&self, shared: &Shared) -> String {
        let caller = operator_of(&shared.acme);
        let (status, enabled) = self
            .send(&caller, Method::POST, &shared.badge(), None)
            .await;
        assert_eq!(status, StatusCode::CREATED, "{enabled}");
        enabled["badgeId"].as_str().unwrap_or_default().to_owned()
    }
}

#[tokio::test]
async fn a_report_link_needs_a_profile_and_works_a_week_by_default() {
    let server = server().await;
    let [acme, other] = two_workspaces();
    let bare = server.project(&acme);
    let caller = operator_of(&acme);
    let share = format!("/v1/projects/{}/submissions/report/share", bare.uuid());
    let early = server
        .raw(Some(&caller), Method::POST, &share, Some(json!({})))
        .await;
    assert_eq!(early.status, StatusCode::NOT_FOUND);
    assert_eq!(
        early.json()["message"],
        "Save the product profile before sharing its report."
    );
    assert_eq!(early.cache, "private, no-store");

    let shared = Shared::of(&server).await;
    let off = json!({ "shared": false, "expiresAt": null });
    assert_eq!(server.share_status(&shared).await, off);
    for (hours, sentence) in [
        (0, "hours must not be less than 1"),
        (721, "hours must not be greater than 720"),
    ] {
        let body = Some(json!({ "hours": hours }));
        let (status, refused) = server
            .send(&caller, Method::POST, &shared.share(), body)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
        assert!(refused.to_string().contains(sentence), "{refused}");
    }
    let stranger = operator_of(&other);
    let (status, _) = server
        .send(&stranger, Method::POST, &shared.share(), Some(json!({})))
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another workspace has no such project"
    );

    let issued = server
        .raw(
            Some(&caller),
            Method::POST,
            &shared.share(),
            Some(json!({})),
        )
        .await;
    assert_eq!(issued.status, StatusCode::CREATED, "{}", issued.text);
    assert_eq!(issued.cache, "private, no-store");
    let issued = issued.json();
    let token = issued["token"].as_str().unwrap_or_default().to_owned();
    assert!(token.starts_with("pssr_") && token.len() == 48, "{token}");
    assert_eq!(
        issued["expiresAt"], "2026-03-09T09:00:00.000Z",
        "a week by default"
    );
    let live = json!({ "shared": true, "expiresAt": "2026-03-09T09:00:00.000Z" });
    assert_eq!(server.share_status(&shared).await, live);

    let txn = server
        .database
        .app()
        .await
        .plain_txn()
        .await
        .expect("a transaction");
    let kept = link::Entity::find()
        .all(txn.conn())
        .await
        .expect("the links");
    txn.commit().await.expect("committed");
    assert_eq!(kept.len(), 1);
    assert_ne!(kept[0].secret, token, "only a digest of the token is kept");
    assert_eq!(kept[0].secret.len(), 64);
}

#[tokio::test]
async fn a_report_link_opens_the_report_of_its_project_and_nothing_more() {
    let server = server().await;
    let shared = Shared::of(&server).await;
    let token = server.issue(&shared, json!({})).await;
    let unavailable = Err(UNAVAILABLE.to_owned());
    assert_eq!(
        server.open_link(&shared.acme, "").await,
        unavailable,
        "no link at all"
    );
    let guessed = format!("pssr_{}", "a".repeat(43));
    assert_eq!(server.open_link(&shared.acme, &guessed).await, unavailable);
    let linked = server
        .open_link(&shared.acme, &token)
        .await
        .expect("the link opens");
    assert_eq!(linked.workspace.id, shared.acme.id);
    assert_eq!(linked.record, shared.project.uuid());

    let reader = holder(linked);
    let report = server
        .raw(Some(&reader), Method::GET, &shared.shared_report(), None)
        .await;
    assert_eq!(report.status, StatusCode::OK, "{}", report.text);
    assert_eq!(report.cache, "private, no-store");
    assert!(
        !report.text.contains(&shared.acme.id.uuid().to_string()),
        "no workspace id"
    );
    let report = report.json();
    assert_eq!(
        members(&report),
        ["entries", "expiresAt", "ownSite", "product"]
    );
    let caller = operator_of(&shared.acme);
    let lines = format!("/v1/projects/{}/submissions/report", shared.project.uuid());
    let (_, own_lines) = server.send(&caller, Method::GET, &lines, None).await;
    assert_eq!(
        report["entries"], own_lines,
        "the lines the workspace reads, and nothing more"
    );
    let ids = [&own_lines[0]["submissionId"], &own_lines[1]["submissionId"]];
    assert_eq!(
        ids,
        [
            &json!(shared.listed.to_string()),
            &json!(shared.draft.to_string())
        ]
    );
    let product = json!({
        "name": "Pg Bridge",
        "kind": "mcp-server",
        "summary": "Query PostgreSQL databases from any MCP client.",
    });
    assert_eq!(report["product"], product);
    assert_eq!(report["expiresAt"], "2026-03-09T09:00:00.000Z");
    let site = json!({
        "site": "pg-bridge.example.com",
        "firstSentAt": null,
        "before": null,
        "latest": { "referringDomains": null, "monthlyVisits": null },
    });
    assert_eq!(
        report["ownSite"], site,
        "the shared report carries the product site figures"
    );

    let paged = format!("{}?limit=1&offset=1", shared.shared_report());
    let paged = server
        .raw(Some(&reader), Method::GET, &paged, None)
        .await
        .json();
    assert_eq!(
        paged["entries"][0]["submissionId"],
        shared.draft.to_string()
    );
    let elsewhere = format!(
        "/v1/shared/submission-reports/{}",
        server.project(&shared.acme).uuid()
    );
    let elsewhere = server
        .raw(Some(&reader), Method::GET, &elsewhere, None)
        .await;
    assert_eq!(
        elsewhere.status,
        StatusCode::NOT_FOUND,
        "a link opens its own project only"
    );
    assert_eq!(elsewhere.json()["message"], UNAVAILABLE);
}

#[tokio::test]
async fn a_report_link_ends_when_it_is_replaced_runs_out_or_is_revoked() {
    let server = server().await;
    let shared = Shared::of(&server).await;
    let token = server.issue(&shared, json!({})).await;
    let reader = holder(
        server
            .open_link(&shared.acme, &token)
            .await
            .expect("the link opens"),
    );
    let unavailable = Err(UNAVAILABLE.to_owned());

    let newer = server.issue(&shared, json!({ "hours": 24 })).await;
    let replaced = server.open_link(&shared.acme, &token).await;
    assert_eq!(replaced, unavailable, "a new link replaces the old one");
    assert!(server.open_link(&shared.acme, &newer).await.is_ok());

    server.host.clock().advance(Duration::hours(24));
    let ran_out = server.open_link(&shared.acme, &newer).await;
    assert_eq!(ran_out, unavailable, "a link ends with its hours");
    let off = json!({ "shared": false, "expiresAt": null });
    assert_eq!(server.share_status(&shared).await, off);
    let ended = server
        .raw(Some(&reader), Method::GET, &shared.shared_report(), None)
        .await;
    assert_eq!(ended.status, StatusCode::NOT_FOUND);
    assert_eq!(
        ended.json()["message"],
        UNAVAILABLE,
        "an ended link reads like a wrong one"
    );

    let third = server.issue(&shared, json!({})).await;
    assert!(server.open_link(&shared.acme, &third).await.is_ok());
    let caller = operator_of(&shared.acme);
    let revoked = server
        .send(&caller, Method::DELETE, &shared.share(), None)
        .await;
    assert_eq!(revoked.1, off);
    assert_eq!(server.open_link(&shared.acme, &third).await, unavailable);
    assert_eq!(server.share_status(&shared).await, off);
}

#[tokio::test]
async fn a_badge_needs_a_profile_and_stays_off_until_someone_turns_it_on() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let bare = server.project(&acme);
    let caller = operator_of(&acme);
    let badge = format!("/v1/projects/{}/submissions/badge", bare.uuid());
    let (status, early) = server.send(&caller, Method::POST, &badge, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        early["message"],
        "Save the product profile before turning on its badge."
    );

    let shared = Shared::of(&server).await;
    let off = json!({ "enabled": false, "badgeId": null, "createdAt": null });
    let (_, read) = server
        .send(&caller, Method::GET, &shared.badge(), None)
        .await;
    assert_eq!(read, off, "off until someone turns it on");
    let stranger = operator_of(&shared.other);
    for method in [Method::GET, Method::POST, Method::DELETE] {
        let (status, _) = server
            .send(&stranger, method.clone(), &shared.badge(), None)
            .await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "{method} from another workspace"
        );
    }
    let (status, enabled) = server
        .send(&caller, Method::POST, &shared.badge(), None)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{enabled}");
    let id = enabled["badgeId"].as_str().unwrap_or_default();
    assert!(id.starts_with("plb_") && id.len() == 26, "{id}");
    assert_eq!(enabled["createdAt"], "2026-03-02T09:00:00.000Z");
    let (_, read) = server
        .send(&caller, Method::GET, &shared.badge(), None)
        .await;
    assert_eq!(read, enabled);
}

#[tokio::test]
async fn a_badge_shows_the_live_listings_and_nothing_more() {
    let server = server().await;
    let shared = Shared::of(&server).await;
    let id = server.enable(&shared).await;
    let drawn = server
        .raw(None, Method::GET, &public(&format!("{id}/badge.svg")), None)
        .await;
    assert_eq!(drawn.status, StatusCode::OK, "{}", drawn.text);
    assert_eq!(drawn.kind, "image/svg+xml; charset=utf-8");
    assert_eq!(drawn.cache, "public, max-age=300");
    assert!(
        drawn.text.contains("<title>Listed on 1 site</title>"),
        "{}",
        drawn.text
    );

    let evidence = server.raw(None, Method::GET, &public(&id), None).await;
    assert_eq!(evidence.status, StatusCode::OK, "{}", evidence.text);
    assert_eq!(evidence.cache, "no-store");
    assert!(
        !evidence.text.contains(&shared.acme.id.uuid().to_string()),
        "no workspace id"
    );
    let shown = evidence.json();
    assert_eq!(members(&shown), ["entries", "listed", "product"]);
    let product = json!({
        "name": "Pg Bridge",
        "kind": "mcp-server",
        "summary": "Query PostgreSQL databases from any MCP client.",
    });
    assert_eq!(shown["product"], product);
    assert_eq!(shown["listed"], 1);
    let entries = shown["entries"].as_array().cloned().unwrap_or_default();
    assert_eq!(entries.len(), 1, "the draft stays private");
    assert_eq!(entries[0]["address"], PULL);
    let line = [
        "address",
        "destination",
        "destinationKind",
        "lastCheckedAt",
        "listedSince",
    ];
    assert_eq!(members(&entries[0]), line);
}

#[tokio::test]
async fn a_badge_ends_when_it_is_replaced_or_turned_off_and_not_before() {
    let server = server().await;
    let shared = Shared::of(&server).await;
    let id = server.enable(&shared).await;
    let newer = server.enable(&shared).await;
    assert_ne!(newer, id);
    let guessed = format!("plb_{}", "a".repeat(22));
    for gone in [
        id.clone(),
        format!("{id}/badge.svg"),
        guessed,
        "anything".to_owned(),
    ] {
        let answer = server.raw(None, Method::GET, &public(&gone), None).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{gone}");
        assert_eq!(answer.json()["message"], NO_BADGE);
    }
    server.host.clock().advance(Duration::days(400));
    let later = server.raw(None, Method::GET, &public(&newer), None).await;
    assert_eq!(
        later.status,
        StatusCode::OK,
        "a badge works until it is turned off"
    );

    let caller = operator_of(&shared.acme);
    let off = json!({ "enabled": false, "badgeId": null, "createdAt": null });
    let (_, turned_off) = server
        .send(&caller, Method::DELETE, &shared.badge(), None)
        .await;
    assert_eq!(turned_off, off);
    let image = public(&format!("{newer}/badge.svg"));
    let gone = server.raw(None, Method::GET, &image, None).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    assert_eq!(
        gone.json()["message"],
        NO_BADGE,
        "a badge turned off reads like one never made"
    );
    let (_, read) = server
        .send(&caller, Method::GET, &shared.badge(), None)
        .await;
    assert_eq!(read, off);
}

#[tokio::test]
async fn only_a_person_who_changes_the_project_makes_or_ends_a_link() {
    let server = server().await;
    let shared = Shared::of(&server).await;
    let (share, badge) = (shared.share(), shared.badge());
    let viewer = person_of(&shared.acme, Role::Viewer);
    for (method, path) in [
        (Method::POST, &share),
        (Method::DELETE, &share),
        (Method::POST, &badge),
        (Method::DELETE, &badge),
    ] {
        let body = (method == Method::POST).then(|| json!({}));
        let refused = server
            .guarded(Some(&viewer), method.clone(), path, body)
            .await;
        assert_eq!(
            refused.status,
            StatusCode::FORBIDDEN,
            "{method} {path}: {}",
            refused.text
        );
    }
    let read = server
        .guarded(Some(&viewer), Method::GET, &share, None)
        .await;
    assert_eq!(
        read.status,
        StatusCode::OK,
        "a viewer reads whether a link is live"
    );

    let person = Person {
        id: PersonId(Uuid::from_u128(6)),
        own_workspace: shared.acme.id,
        role: Role::Owner,
    };
    let visitor = Principal {
        workspace: shared.acme.clone(),
        caller: Caller::Visitor {
            person,
            expires_at: None,
        },
    };
    for (path, action) in [
        (&share, "share the results report"),
        (&badge, "publish a listing badge"),
    ] {
        let refused = server
            .guarded(Some(&visitor), Method::POST, path, Some(json!({})))
            .await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
        assert!(refused.text.contains(action), "{}", refused.text);
    }
    let editor = person_of(&shared.acme, Role::Editor);
    let made = server
        .guarded(Some(&editor), Method::POST, &share, Some(json!({})))
        .await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.text);
    let made = server
        .guarded(Some(&editor), Method::POST, &badge, None)
        .await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.text);
}

#[tokio::test]
async fn a_link_opens_the_shared_report_alone_and_a_badge_needs_no_credential() {
    let server = server().await;
    let shared = Shared::of(&server).await;
    let token = server.issue(&shared, json!({})).await;
    let reader = holder(
        server
            .open_link(&shared.acme, &token)
            .await
            .expect("the link opens"),
    );
    let read = server
        .guarded(Some(&reader), Method::GET, &shared.shared_report(), None)
        .await;
    assert_eq!(read.status, StatusCode::OK, "{}", read.text);
    let lines = format!("/v1/projects/{}/submissions/report", shared.project.uuid());
    for elsewhere in [shared.share(), shared.badge(), lines] {
        let refused = server
            .guarded(Some(&reader), Method::GET, &elsewhere, None)
            .await;
        assert_ne!(
            refused.status,
            StatusCode::OK,
            "a link opens the shared report only: {elsewhere}"
        );
    }
    let editor = person_of(&shared.acme, Role::Editor);
    let member = server
        .guarded(Some(&editor), Method::GET, &shared.shared_report(), None)
        .await;
    assert_ne!(
        member.status,
        StatusCode::OK,
        "the shared report opens with its link only"
    );

    let id = server.enable(&shared).await;
    let image = public(&format!("{id}/badge.svg"));
    let drawn = server.guarded(None, Method::GET, &image, None).await;
    assert_eq!(
        drawn.status,
        StatusCode::OK,
        "nobody needs a credential for the badge"
    );
    let evidence = server.guarded(None, Method::GET, &public(&id), None).await;
    assert_eq!(evidence.status, StatusCode::OK, "{}", evidence.text);
}

#[tokio::test]
async fn the_module_writes_the_page_and_the_image_a_badge_hands_out() {
    let pages = SubmissionsModule.pages();
    assert_eq!(
        pages.paths(),
        ["/listed/{badge_id}", "/listed/{badge_id}/badge.svg"]
    );
}

#[tokio::test]
async fn a_readme_reader_follows_the_badge_to_the_listings_behind_it() {
    let server = server().await;
    let shared = Shared::of(&server).await;
    let id = server.enable(&shared).await;
    let evidence = server.raw(None, Method::GET, &public(&id), None).await;
    let destination = evidence.json()["entries"][0]["destination"].clone();
    let destination = destination.as_str().unwrap_or_default().to_owned();
    assert!(!destination.is_empty(), "{}", evidence.text);

    let page = server.page(&format!("/listed/{id}")).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert_eq!(page.kind, "text/html; charset=utf-8");
    assert_eq!(page.cache, "no-store");
    assert_eq!(page.headers["x-robots-tag"], "noindex, nofollow");
    assert_eq!(page.headers["x-content-type-options"], "nosniff");
    let policy = page.headers[header::CONTENT_SECURITY_POLICY]
        .to_str()
        .unwrap_or_default();
    assert!(policy.starts_with("default-src 'none'"), "{policy}");
    assert!(!policy.contains("script"), "{policy}");
    for shown in [
        "<h1>Where Pg Bridge is listed</h1>",
        "<p>Query PostgreSQL databases from any MCP client.</p>",
        "Listed on 1 site. Pinler reads each listing again to check it is still there.",
        &format!("<td>{destination}</td>"),
        &format!(r#"<a href="{PULL}" rel="nofollow noreferrer">"#),
    ] {
        assert!(page.text.contains(shown), "{shown}: {}", page.text);
    }
    assert!(!page.text.contains("<script"));
    assert!(
        !page.text.contains("no longer follows"),
        "the draft stays private"
    );
    assert!(!page.text.contains(&shared.acme.id.uuid().to_string()));
}

#[tokio::test]
async fn the_badge_image_is_served_to_anyone_at_the_address_of_the_badge() {
    let server = server().await;
    let shared = Shared::of(&server).await;
    let id = server.enable(&shared).await;
    let image = server.page(&format!("/listed/{id}/badge.svg")).await;
    assert_eq!(image.status, StatusCode::OK, "{}", image.text);
    assert_eq!(image.kind, "image/svg+xml; charset=utf-8");
    assert_eq!(image.cache, "public, max-age=300");
    let policy = &image.headers[header::CONTENT_SECURITY_POLICY];
    assert_eq!(policy, "default-src 'none'; style-src 'unsafe-inline'");
    assert_eq!(image.headers["x-content-type-options"], "nosniff");
    assert!(image.text.contains("<title>Listed on 1 site</title>"));
    let drawn = server
        .raw(None, Method::GET, &public(&format!("{id}/badge.svg")), None)
        .await;
    assert_eq!(image.text, drawn.text, "the same image as the operation");
}

#[tokio::test]
async fn a_badge_that_was_turned_off_or_never_existed_answers_not_found() {
    let server = server().await;
    let shared = Shared::of(&server).await;
    let id = server.enable(&shared).await;
    let newer = server.enable(&shared).await;
    let guessed = format!("plb_{}", "z".repeat(22));
    for gone in [&id, &guessed, &"anything".to_owned()] {
        let page = server.page(&format!("/listed/{gone}")).await;
        assert_eq!(page.status, StatusCode::NOT_FOUND, "{gone}");
        assert_eq!(page.kind, "text/html; charset=utf-8");
        assert!(
            page.text.contains("<h1>This badge is off</h1>"),
            "{}",
            page.text
        );
        assert!(page.text.contains("Ask them for the current one."));
        let image = server.page(&format!("/listed/{gone}/badge.svg")).await;
        assert_eq!(image.status, StatusCode::NOT_FOUND, "{gone}");
        assert_eq!(image.json()["message"], NO_BADGE);
    }
    let live = server.page(&format!("/listed/{newer}")).await;
    assert_eq!(live.status, StatusCode::OK);

    let caller = operator_of(&shared.acme);
    server
        .send(&caller, Method::DELETE, &shared.badge(), None)
        .await;
    let off = server.page(&format!("/listed/{newer}")).await;
    assert_eq!(off.status, StatusCode::NOT_FOUND);
    assert!(off.text.contains("This badge is off"));
}
