// SPDX-License-Identifier: Apache-2.0
//! Press releases as the old server kept them: drafted, checked, approved as read, exported, archived and restored.

use axum::http::{Method, Request, StatusCode};
use ever_pinler_core::id::IdGenerator;
use ever_pinler_core::principal::{Role, Workspace};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::EntityTrait as _;
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use super::links::person_of;
use super::{FakeMentions, Server, Setup, built};
use crate::http::press::{STALE, save};
use crate::tables::kinds::ReleaseState;
use crate::tables::release;

/// Everything a release needs, with a quote the speaker agreed to.
fn complete() -> Value {
    json!({
        "headline": "Pg Bridge 2.0 reads replicas",
        "city": "Lyon",
        "releaseDate": "2026-12-15",
        "body": "Pg Bridge 2.0 is out today.",
        "about": "Pg Bridge is an open-source server for PostgreSQL.",
        "contactName": "Marie Laurent",
        "contactEmail": "press@pg-bridge.example.com",
        "quotes": [{
            "text": "We moved every report to a replica in a day.",
            "speaker": "Dana Ortiz",
            "role": "CTO, Example Salons",
            "confirmed": true,
        }],
    })
}

/// The members of `more` over the members of `base`.
fn with(base: &Value, more: &Value) -> Value {
    let mut joined = base.clone();
    if let (Some(into), Some(from)) = (joined.as_object_mut(), more.as_object()) {
        for (name, value) in from {
            into.insert(name.clone(), value.clone());
        }
    }
    joined
}

fn codes(release: &Value) -> Vec<&str> {
    let Some(checks) = release["checks"].as_array() else {
        return Vec::new();
    };
    checks
        .iter()
        .filter_map(|check| check["code"].as_str())
        .collect()
}

pub(super) struct Press<'a> {
    pub(super) server: &'a Server,
    pub(super) workspace: &'a Workspace,
    pub(super) project: ProjectId,
}

impl Press<'_> {
    fn path(&self, rest: &str) -> String {
        format!("/v1/projects/{}/press-releases{rest}", self.project.uuid())
    }

    pub(super) async fn call(
        &self,
        method: Method,
        rest: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let caller = operator_of(self.workspace);
        self.server
            .send(&caller, method, &self.path(rest), body)
            .await
    }

    pub(super) async fn ok(&self, method: Method, rest: &str, body: Option<Value>) -> Value {
        let (status, answer) = self.call(method, rest, body).await;
        assert!(status.is_success(), "{status} {answer}");
        answer
    }

    async fn change(&self, id: &Value, body: Value) -> (StatusCode, Value) {
        let rest = format!("/{}", id.as_str().unwrap_or_default());
        self.call(Method::PATCH, &rest, Some(body)).await
    }

    async fn step(&self, id: &Value, step: &str, body: Option<Value>) -> (StatusCode, Value) {
        let rest = format!("/{}/{step}", id.as_str().unwrap_or_default());
        self.call(Method::POST, &rest, body).await
    }

    async fn export(&self, id: &Value, format: &str) -> (StatusCode, Value) {
        let rest = format!("/{}/export{format}", id.as_str().unwrap_or_default());
        self.call(Method::GET, &rest, None).await
    }

    /// A release with everything it needs, approved.
    pub(super) async fn approved(&self) -> Value {
        let created = self
            .ok(Method::POST, "", Some(json!({ "kind": "version" })))
            .await;
        let ready = with(&complete(), &json!({ "revision": 1 }));
        let (status, ready) = self.change(&created["id"], ready).await;
        assert_eq!(status, StatusCode::OK, "{ready}");
        let hash = json!({ "contentHash": ready["contentHash"] });
        let (status, approved) = self.step(&created["id"], "approve", Some(hash)).await;
        assert_eq!(status, StatusCode::OK, "{approved}");
        approved
    }

    /// The product profile, whose description closes every new release.
    pub(super) async fn profiled(&self) {
        let profile = json!({
            "name": "Pg Bridge",
            "kind": "other",
            "summary": "PostgreSQL for any client.",
            "description": "Pg Bridge is an open-source server for PostgreSQL.",
            "websiteUrl": "https://pg-bridge.example.com",
            "pricing": "free",
            "openSource": true,
            "categories": ["databases"],
        });
        let (status, saved) = self
            .server
            .send(
                &operator_of(self.workspace),
                Method::PUT,
                &format!("/v1/projects/{}/profile", self.project.uuid()),
                Some(profile),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
    }
}

async fn ready() -> (Server, [Workspace; 2], ProjectId) {
    let [acme, birch] = two_workspaces();
    let server = built(Setup::default()).await;
    let project = server.project(&acme);
    (server, [acme, birch], project)
}

/// The contact of a new release is the person who writes for the project, where the workspace keeps one.
#[tokio::test]
async fn a_release_starts_with_the_sender_of_the_pitches_as_its_contact() {
    let [acme, _] = two_workspaces();
    let mentions = FakeMentions::default();
    let server = built(Setup {
        mentions: Some(mentions.clone()),
        ..Setup::default()
    })
    .await;
    let [saved, unsaved] = [server.project(&acme), server.project(&acme)];
    mentions.add_sender(acme.id, saved, "Marie Laurent");
    for (project, contact) in [(saved, "Marie Laurent"), (unsaved, "")] {
        let press = Press {
            server: &server,
            workspace: &acme,
            project,
        };
        let started = Some(json!({ "kind": "launch" }));
        let started = press.ok(Method::POST, "", started).await;
        assert_eq!(started["contactName"], contact);
        assert_eq!(started["contactEmail"], Value::Null);
    }
}

#[tokio::test]
async fn a_release_is_drafted_approved_as_read_and_exported() {
    let (server, [acme, _], project) = ready().await;
    let press = Press {
        server: &server,
        workspace: &acme,
        project,
    };
    let bare = press
        .ok(Method::POST, "", Some(json!({ "kind": "launch" })))
        .await;
    let started = [
        &bare["about"],
        &bare["contactName"],
        &bare["state"],
        &bare["revision"],
    ];
    assert_eq!(
        started,
        [&json!(""), &json!(""), &json!("draft"), &json!(1)]
    );

    press.profiled().await;
    let headline = json!({ "kind": "version", "headline": "  Pg Bridge 2.0 reads replicas " });
    let created = press.ok(Method::POST, "", Some(headline)).await;
    assert_eq!(created["headline"], "Pg Bridge 2.0 reads replicas");
    assert_eq!(
        created["about"],
        "Pg Bridge is an open-source server for PostgreSQL."
    );
    let id = &created["id"];
    let hash = json!({ "contentHash": created["contentHash"] });
    let (status, early) = press.step(id, "approve", Some(hash)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        early["message"],
        "Add the city and the release date. A release opens with both."
    );

    let unconfirmed = json!([with(
        &complete()["quotes"][0],
        &json!({ "confirmed": false })
    )]);
    let draft = with(
        &complete(),
        &json!({ "revision": 1, "quotes": unconfirmed }),
    );
    let (status, draft) = press.change(id, draft).await;
    assert_eq!(status, StatusCode::OK, "{draft}");
    let read = [
        &draft["revision"],
        &draft["releaseDate"],
        &draft["quotes"][0]["confirmed"],
    ];
    assert_eq!(read, [&json!(2), &json!("2026-12-15"), &json!(false)]);
    assert_eq!(codes(&draft), ["quote-not-confirmed", "body-length"]);
    let hash = json!({ "contentHash": draft["contentHash"] });
    let (status, blocked) = press.step(id, "approve", Some(hash.clone())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        blocked["message"],
        "Confirm that Dana Ortiz agreed to be quoted with these words."
    );

    let (status, late) = press
        .change(id, json!({ "revision": 1, "city": "Paris" }))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        late["message"],
        "The release changed since revision 1. Read it again."
    );
    let quotes = json!({ "revision": 2, "quotes": complete()["quotes"] });
    let (_, ready) = press.change(id, quotes).await;
    let (status, outdated) = press.step(id, "approve", Some(hash)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        outdated["message"],
        "The release changed since you read it. Read it again, then approve it."
    );
    let hash = json!({ "contentHash": ready["contentHash"] });
    let (status, approved) = press.step(id, "approve", Some(hash)).await;
    let shown = [
        &approved["state"],
        &approved["approved"],
        &approved["revision"],
    ];
    assert_eq!(
        (status, shown),
        (
            StatusCode::OK,
            [&json!("approved"), &json!(true), &json!(4)]
        )
    );
}

#[tokio::test]
async fn an_approved_release_is_exported_and_a_change_to_nothing_keeps_it() {
    let (server, [acme, _], project) = ready().await;
    let press = Press {
        server: &server,
        workspace: &acme,
        project,
    };
    let approved = press.approved().await;
    let id = &approved["id"];
    let (_, unchanged) = press
        .change(id, json!({ "revision": 3, "city": "Lyon" }))
        .await;
    assert_eq!(
        [&unchanged["state"], &unchanged["revision"]],
        [&json!("approved"), &json!(3)]
    );
    let (_, text) = press.export(id, "?format=text").await;
    assert_eq!(text["approved"], true);
    let opening =
        "Pg Bridge 2.0 reads replicas\n\nLYON, December 15, 2026: Pg Bridge 2.0 is out today.\n";
    assert!(
        text["content"]
            .as_str()
            .unwrap_or_default()
            .starts_with(opening),
        "{text}"
    );
    let (_, markdown) = press.export(id, "").await;
    assert!(
        markdown["content"]
            .as_str()
            .unwrap_or_default()
            .starts_with("# Pg Bridge")
    );
    let (status, refused) = press.export(id, "?format=pdf").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(refused["message"], "Give format as markdown, html or text.");
}

#[tokio::test]
async fn an_archived_release_comes_back_as_it_was_and_the_list_counts_every_state() {
    let (server, [acme, _], project) = ready().await;
    let press = Press {
        server: &server,
        workspace: &acme,
        project,
    };
    let bare = press
        .ok(Method::POST, "", Some(json!({ "kind": "launch" })))
        .await;
    server.host.clock().advance(Duration::minutes(1));
    let approved = press.approved().await;
    let id = &approved["id"];
    let (_, archived) = press.step(id, "archive", None).await;
    assert_eq!(archived["state"], "archived");
    let (_, again) = press.step(id, "archive", None).await;
    assert_eq!(
        again["revision"], archived["revision"],
        "an archived release stays as it is"
    );
    let revision = archived["revision"].clone();
    let (status, refused) = press
        .change(id, json!({ "revision": revision, "city": "Paris" }))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        refused["message"],
        "This release is archived. Restore it before changing it."
    );
    let hash = json!({ "contentHash": archived["contentHash"] });
    let (status, _) = press.step(id, "approve", Some(hash)).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "an archived release is not approved"
    );

    let (_, restored) = press.step(id, "restore", None).await;
    assert_eq!(
        [&restored["state"], &restored["approved"]],
        [&json!("approved"), &json!(true)]
    );
    let subheading = json!({
        "revision": restored["revision"],
        "city": "Paris",
        "subheading": "Reports no longer slow the app",
    });
    let (_, changed) = press.change(id, subheading).await;
    let dropped = [
        &changed["state"],
        &changed["approved"],
        &changed["approvedAt"],
    ];
    assert_eq!(dropped, [&json!("draft"), &json!(false), &Value::Null]);
    let cleared =
        json!({ "revision": changed["revision"], "subheading": null, "releaseDate": null });
    let (_, cleared) = press.change(id, cleared).await;
    assert_eq!(
        [&cleared["subheading"], &cleared["releaseDate"]],
        [&Value::Null, &Value::Null]
    );
    let spaces = json!({ "revision": cleared["revision"], "subheading": "   ", "city": "Lyon" });
    let (_, spaces) = press.change(id, spaces).await;
    assert_eq!(
        spaces["subheading"],
        Value::Null,
        "a subheading of spaces is none"
    );

    let list = press.ok(Method::GET, "", None).await;
    let ids: Vec<&Value> = list["releases"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|one| &one["id"])
        .collect();
    assert_eq!(ids, [id, &bare["id"]], "the latest changed first");
    assert_eq!(
        list["counts"],
        json!({ "draft": 2, "approved": 0, "archived": 0 })
    );
    let filtered = press.ok(Method::GET, "?state=approved", None).await;
    assert_eq!(
        [&filtered["releases"], &filtered["total"]],
        [&json!([]), &json!(0)]
    );
    let (status, refused) = press.call(Method::GET, "?state=sent", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        refused["message"],
        "Give state as draft, approved or archived."
    );
}

#[tokio::test]
async fn a_change_is_checked_as_before() {
    let (server, [acme, _], project) = ready().await;
    let press = Press {
        server: &server,
        workspace: &acme,
        project,
    };
    let created = press
        .ok(Method::POST, "", Some(json!({ "kind": "event" })))
        .await;
    let id = &created["id"];
    let quote = complete()["quotes"][0].clone();
    let wrong = [
        json!({ "releaseDate": "2026-02-31" }),
        json!({ "releaseDate": "2026-12-15T10:00:00Z" }),
        json!({ "contactEmail": "press" }),
        json!({ "evidence": ["javascript:alert(1)"] }),
        json!({ "quotes": [{ "speaker": "Dana Ortiz" }] }),
        json!({ "quotes": vec![quote.clone(); 6] }),
        json!({ "quotes": [with(&quote, &json!({ "speaker": "D".repeat(121) }))] }),
        json!({ "quotes": [with(&quote, &json!({ "confirmed": "yes" }))] }),
        json!({ "state": "approved" }),
    ];
    for change in wrong {
        let (status, refused) = press
            .change(id, with(&json!({ "revision": 1 }), &change))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{change} {refused}");
    }
    let (_, day) = press
        .change(id, json!({ "revision": 1, "releaseDate": "2026-02-31" }))
        .await;
    assert_eq!(
        day["message"],
        "releaseDate must be a valid ISO 8601 date string"
    );
    let (_, shape) = press
        .change(
            id,
            json!({ "revision": 1, "releaseDate": "2026-12-15T10:00:00Z" }),
        )
        .await;
    assert_eq!(shape["message"], "Give the release date as YYYY-MM-DD.");
    let (_, page) = press
        .change(
            id,
            json!({ "revision": 1, "evidence": ["javascript:alert(1)"] }),
        )
        .await;
    assert_eq!(page["message"], "Give each page as a web address.");
    let (_, text) = press
        .change(
            id,
            json!({ "revision": 1, "quotes": [{ "speaker": "Dana Ortiz" }] }),
        )
        .await;
    assert_eq!(
        text["message"],
        "Give each quote a text of up to 600 characters."
    );
    // A member sent as null where it may only be absent is read as left out, as everywhere in this server.
    for member in [
        "headline",
        "city",
        "body",
        "quotes",
        "evidence",
        "about",
        "contactName",
    ] {
        let (status, kept) = press
            .change(id, json!({ "revision": 1, member: null }))
            .await;
        assert_eq!(
            (status, &kept["revision"]),
            (StatusCode::OK, &json!(1)),
            "{member}"
        );
    }
}

#[tokio::test]
async fn a_release_stays_in_its_workspace_and_a_viewer_changes_none() {
    let (server, [acme, birch], project) = ready().await;
    let press = Press {
        server: &server,
        workspace: &acme,
        project,
    };
    let created = press
        .ok(Method::POST, "", Some(json!({ "kind": "event" })))
        .await;
    let id = &created["id"];
    let (status, missing) = press
        .call(Method::GET, &format!("/{}", Uuid::from_u128(77)), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        missing["message"],
        "This release does not exist in the project."
    );
    let rest = format!("/{}", id.as_str().unwrap_or_default());
    let foreign = [
        (Method::GET, String::new(), None),
        (Method::GET, rest.clone(), None),
        (Method::GET, format!("{rest}/export"), None),
        (Method::POST, format!("{rest}/archive"), Some(json!({}))),
    ];
    for (method, route, body) in foreign {
        let path = press.path(&route);
        let (status, _) = server
            .send(&operator_of(&birch), method.clone(), &path, body)
            .await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "{method} {route} from another workspace"
        );
    }
    let viewer = person_of(&acme, Role::Viewer);
    let request = Request::builder().method(Method::POST).uri(press.path(""));
    let (status, _) = server
        .send_built(&viewer, request, Some(json!({ "kind": "launch" })), true)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a viewer starts no release");
}

/// Rows of the project made straight in its table, as many as asked.
async fn stored(server: &Server, workspace: &Workspace, project: ProjectId, count: usize) {
    let rows = (0..count).map(|_| release::ActiveModel {
        id: Set(server.ids.next()),
        workspace_id: Set(workspace.id.uuid()),
        project_id: Set(project.uuid()),
        state: Set(ReleaseState::Draft),
        kind: Set("launch".to_owned()),
        headline: Set(String::new()),
        subheading: Set(None),
        city: Set(String::new()),
        release_date: Set(None),
        body: Set(String::new()),
        quotes: Set(json!([])),
        evidence: Set(json!([])),
        about: Set(String::new()),
        contact_name: Set(String::new()),
        contact_email: Set(None),
        content_hash: Set("0".repeat(64)),
        approved_hash: Set(None),
        approved_at: Set(None),
        revision: Set(1),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    });
    let scope = TenantScope::for_workspace(workspace.id);
    let txn = server.database.app().await.tenant_txn(&scope).await;
    let txn = txn.expect("a transaction");
    release::Entity::insert_many(rows.collect::<Vec<_>>())
        .exec_without_returning(txn.conn())
        .await
        .expect("releases");
    txn.commit().await.expect("committed");
}

#[tokio::test]
async fn a_project_keeps_two_hundred_releases_and_a_save_from_an_older_read_is_refused() {
    let (server, [acme, _], project) = ready().await;
    let press = Press {
        server: &server,
        workspace: &acme,
        project,
    };
    let created = press
        .ok(Method::POST, "", Some(json!({ "kind": "milestone" })))
        .await;
    let id = created["id"]
        .as_str()
        .and_then(|id| Uuid::parse_str(id).ok())
        .unwrap_or_default();
    let scope = TenantScope::for_workspace(acme.id);
    let txn = server
        .database
        .app()
        .await
        .tenant_txn(&scope)
        .await
        .expect("a transaction");
    let read = release::Entity::find_by_id(id)
        .one(txn.conn())
        .await
        .expect("a read");
    txn.rollback().await.expect("rolled back");
    let read = read.expect("the release");
    let (status, _) = press
        .change(&created["id"], json!({ "revision": 1, "city": "Lyon" }))
        .await;
    assert_eq!(status, StatusCode::OK, "a save raises the revision");
    let txn = server
        .database
        .app()
        .await
        .tenant_txn(&scope)
        .await
        .expect("a transaction");
    let change = release::ActiveModel {
        city: Set("Paris".to_owned()),
        ..Default::default()
    };
    let refused = save(&txn, &read, change, TEST_NOW)
        .await
        .expect_err("a refusal");
    assert_eq!(
        (refused.problem.status, refused.problem.message.as_str()),
        (409, STALE)
    );
    txn.rollback().await.expect("rolled back");

    stored(&server, &acme, project, 199).await;
    let (status, refused) = press
        .call(Method::POST, "", Some(json!({ "kind": "launch" })))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        refused["message"],
        "A project keeps at most 200 releases. Reuse an older one."
    );
}
