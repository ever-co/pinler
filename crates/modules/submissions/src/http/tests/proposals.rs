// SPDX-License-Identifier: Apache-2.0
//! The destinations a workspace proposes for the catalog: kept once each, read by the whole workspace and nobody else,
//! and shown with their destination once the catalog holds them.

use axum::http::{Method, Request, StatusCode};
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::principal::{Role, Workspace};
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::EntityTrait as _;
use serde_json::{Value, json};

use super::links::person_of;
use super::{Server, server};
use crate::tables::kinds::FoundKind;
use crate::tables::proposal;

const PATH: &str = "/v1/destination-proposals";

impl Server {
    async fn propose(&self, workspace: &Workspace, body: Value) -> (StatusCode, Value) {
        let caller = operator_of(workspace);
        self.send(&caller, Method::POST, PATH, Some(body)).await
    }

    async fn proposals(&self, workspace: &Workspace) -> Vec<Value> {
        let caller = operator_of(workspace);
        let (status, answer) = self.send(&caller, Method::GET, PATH, None).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer.as_array().cloned().unwrap_or_default()
    }
}

#[tokio::test]
async fn a_workspace_keeps_what_it_proposes_and_removes_it() {
    let server = server().await;
    let [acme, birch] = two_workspaces();
    let site = json!({
        "url": " https://www.Launch-Pad.example.com/products ",
        "takes": " Tools for cafes. ",
        "rulesUrl": "https://launch-pad.example.com/rules",
    });
    let (status, kept) = server.propose(&acme, site).await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    let list = json!({ "url": "https://github.com/Menu-Lists/awesome-cafes", "takes": " ", "rulesUrl": "" });
    let (status, kept) = server.propose(&acme, list).await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    let shown: Vec<Value> = server
        .proposals(&acme)
        .await
        .into_iter()
        .map(|one| {
            json!([
                one["kind"],
                one["key"],
                one["takes"],
                one["rulesUrl"],
                one["destination"]
            ])
        })
        .collect();
    let expected = [
        json!(["list", "menu-lists/awesome-cafes", null, null, null]),
        json!([
            "site",
            "launch-pad.example.com",
            "Tools for cafes.",
            "https://launch-pad.example.com/rules",
            null
        ]),
    ];
    assert_eq!(shown, expected);
    assert_eq!(server.proposals(&birch).await, Vec::<Value>::new());

    let id = kept[0]["id"].as_str().unwrap_or_default().to_owned();
    let path = format!("{PATH}/{id}");
    let elsewhere = server
        .send(&operator_of(&birch), Method::DELETE, &path, None)
        .await;
    assert_eq!(elsewhere.0, StatusCode::NOT_FOUND, "another workspace");
    let (status, left) = server
        .send(&operator_of(&acme), Method::DELETE, &path, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{left}");
    assert_eq!(left.as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn what_the_catalog_has_what_is_proposed_and_what_is_no_address_is_refused() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let again = "https://launch-pad.example.com";
    let (status, _) = server.propose(&acme, json!({ "url": again })).await;
    assert_eq!(status, StatusCode::OK);
    let address = "Give the https address of a site, or of a repository on GitHub for a list.";
    let cases = [
        (
            json!({ "url": "https://launch-pad.example.com/other" }),
            StatusCode::CONFLICT,
            "This workspace proposed launch-pad.example.com already.",
        ),
        (
            json!({ "url": "https://github.com/example-org/awesome-databases" }),
            StatusCode::CONFLICT,
            "The catalog has Awesome Databases already.",
        ),
        (
            json!({ "url": "http://launch-pad.example.com" }),
            StatusCode::BAD_REQUEST,
            address,
        ),
        (
            json!({ "url": "https://github.com/topics" }),
            StatusCode::BAD_REQUEST,
            address,
        ),
        (
            json!({ "url": "https://other.example.com", "rulesUrl": "rules" }),
            StatusCode::BAD_REQUEST,
            "Give the page with the rules as an https address.",
        ),
    ];
    for (body, expected, sentence) in cases {
        let (status, refused) = server.propose(&acme, body.clone()).await;
        assert_eq!(
            (status, refused["message"].as_str()),
            (expected, Some(sentence)),
            "{body}"
        );
    }
    assert_eq!(server.proposals(&acme).await.len(), 1);
}

#[tokio::test]
async fn a_viewer_reads_the_proposals_and_adds_none() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let viewer = person_of(&acme, Role::Viewer);
    let (status, read) = server.send(&viewer, Method::GET, PATH, None).await;
    assert_eq!((status, read), (StatusCode::OK, json!([])));
    let site = json!({ "url": "https://launch-pad.example.com" });
    let request = Request::builder().method(Method::POST).uri(PATH);
    let (status, _) = server.send_built(&viewer, request, Some(site), true).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a viewer proposes nothing");
    assert_eq!(server.proposals(&acme).await, Vec::<Value>::new());
}

#[tokio::test]
async fn a_workspace_keeps_200_proposals_and_one_more_is_refused() {
    let server = server().await;
    let [acme, birch] = two_workspaces();
    let kept = (0..200).map(|number| {
        let key = format!("site-{number}.example.com");
        proposal::ActiveModel {
            id: Set(SystemIds.next()),
            workspace_id: Set(acme.id.uuid()),
            kind: Set(FoundKind::Site),
            url: Set(format!("https://{key}")),
            key: Set(key),
            takes: Set(None),
            rules_url: Set(None),
            proposed_at: Set(TEST_NOW),
        }
    });
    let owner = server.database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let kept = proposal::Entity::insert_many(kept).exec_without_returning(txn.conn());
    kept.await.expect("200 proposals");
    txn.commit().await.expect("kept");
    let site = json!({ "url": "https://one-more.example.com" });
    let (status, refused) = server.propose(&acme, site.clone()).await;
    let sentence = "A workspace keeps at most 200 proposals. Remove one first.";
    let expected = (StatusCode::CONFLICT, Some(sentence));
    assert_eq!((status, refused["message"].as_str()), expected);
    assert_eq!(server.proposals(&acme).await.len(), 200);
    let (status, _) = server.propose(&birch, site).await;
    assert_eq!(status, StatusCode::OK, "another workspace has its own 200");
}
