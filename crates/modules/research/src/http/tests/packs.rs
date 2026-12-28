// SPDX-License-Identifier: Apache-2.0
//! Research packs, call by call against what the old server answered (`tests/golden/api/packs.jsonl`), with the three
//! suppliers the built-in packs name.

use std::path::Path;

use axum::http::{Method, StatusCode};
use ever_pinler_core::moment;
use ever_pinler_core::name::PluginId;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Metering, Offer};
use ever_pinler_plugin_api::settings::{Choices, Field};
use ever_pinler_projects_api::Project;
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use sea_orm::sea_query::Expr;
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{PROJECT, Server, project, server, server_with};
use crate::ResearchModule;
use crate::named_id::named_id;
use crate::tables::watch;

const SHOP: Uuid = Uuid::from_u128(0x0195_5000_0000_7000_8000_0000_0000_5409);
const TIENDA: Uuid = Uuid::from_u128(0x0195_5000_0000_7000_8000_0000_0000_7e4a);
/// Before this recorded call a person gave the first check another name.
const RENAMED_BEFORE: usize = 12;

/// The checks of the built-in packs, in the order the recording numbers them after the projects.
const RETAIL: [&str; 3] = [
    "retail-discovery/return-policy",
    "retail-discovery/buyer-question",
    "retail-discovery/storefront",
];
const SPANISH: [&str; 2] = ["search-es/opiniones", "search-es/pregunta"];

fn supplier(id: &'static str, title: &str, saved_as: &'static str, offer: Offer) -> Manifest {
    Manifest::plugin(
        PluginId::from_static(id),
        title,
        "It answers nothing.",
        Version::new(0, 1, 0),
    )
    .stored_as(saved_as)
    .offers::<dyn ResearchProvider>(vec![offer])
}

/// Of the three, only the site audit is set up.
fn add_suppliers(server: &Server) {
    let device = Field::select("device", "Device", Choices::plain(&["desktop", "mobile"]));
    let rank = Offer::new("rank", "Rank tracking.")
        .metering(Metering::PerCall)
        .fields(vec![
            Field::text("keyword", "Keyword").required(),
            device.required(),
            Field::text("country", "Country code (if different from project)"),
        ]);
    let answers = Offer::new("answers", "Answers.")
        .metering(Metering::PerCall)
        .fields(vec![
            Field::text("prompt", "Buyer question").required(),
            Field::text("brand", "Brand name to match"),
        ]);
    let audit = Offer::new("audit", "Site audit.").fields(vec![
        Field::text("url", "Starting URL").required(),
        Field::whole("maxPages", "Maximum pages (1\u{2013}50)"),
    ]);
    let all = [
        (supplier("example.serp", "SerpApi", "serpapi", rank), false),
        (
            supplier("example.search", "SearchApi", "searchapi", answers),
            false,
        ),
        (
            supplier("example.audit", "Site audit", "page-audit", audit),
            true,
        ),
    ];
    for (manifest, is_configured) in all {
        server.supplier.add(manifest, is_configured);
    }
}

async fn shops() -> Server {
    let [acme, _] = two_workspaces();
    let shop = Project {
        name: "Shop".to_owned(),
        domain: "shop.example.org".to_owned(),
        ..project(SHOP, &acme)
    };
    let tienda = Project {
        name: "Tienda".to_owned(),
        domain: "es.example.org".to_owned(),
        market: "ES".to_owned(),
        language: "es-ES".to_owned(),
        ..project(TIENDA, &acme)
    };
    let server = server_with(vec![shop, tienda]).await;
    add_suppliers(&server);
    server
}

fn recorded() -> Vec<Value> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/golden/api");
    let text = std::fs::read_to_string(folder.join("packs.jsonl")).expect("the recording");
    let lines = text.lines();
    lines
        .map(|line| serde_json::from_str(line).expect("a recorded call"))
        .collect()
}

fn check_of(project: Uuid, check: &str) -> Uuid {
    named_id(project, &format!("pinler/pack/{check}"))
}

/// A recorded value with the ids and the time of this test. Each recorded server numbers its ids as they appear.
fn here(value: &Value, recorded_server: u64) -> Value {
    let retail = RETAIL.map(|check| check_of(SHOP, check));
    let spanish = SPANISH.map(|check| check_of(TIENDA, check));
    let mut ids = vec![SHOP];
    if recorded_server == 1 {
        ids.push(TIENDA);
    }
    ids.extend(retail);
    ids.extend(spanish);
    let mut text = value.to_string();
    for (place, id) in ids.iter().enumerate() {
        text = text.replace(&format!("<id:{}>", place + 1), &id.to_string());
    }
    let now = moment::text(TEST_NOW).expect("a moment");
    for time in 1..=3 {
        text = text.replace(&format!("<time:{time}>"), &now);
    }
    serde_json::from_str(&text).expect("JSON")
}

/// The rows of a list by their ids: the ids are made of the project, so the recording has them in another order.
fn by_id(mut value: Value) -> Value {
    if let Some(rows) = value.as_array_mut() {
        rows.sort_by_key(|row| row["id"].to_string());
    }
    value
}

impl Server {
    async fn rename(&self, id: Uuid, name: &str) {
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let cx = self.host.context(&ResearchModule);
        let txn = cx.txn(&scope).await.expect("a transaction");
        watch::Entity::update_many()
            .col_expr(watch::Column::Name, Expr::value(name))
            .filter(watch::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(watch::Column::Id.eq(id))
            .exec(txn.conn())
            .await
            .expect("the new name");
        txn.commit().await.expect("the name is kept");
    }
}

#[tokio::test]
async fn packs_answer_as_the_old_server_did() {
    let server = shops().await;
    let [acme, other] = two_workspaces();
    let mut compared = 0;
    for (place, call) in recorded().into_iter().enumerate() {
        let (asked, answered) = (&call["request"], &call["answer"]);
        let recorded_server = call["server"].as_u64().unwrap_or_default();
        let path = here(&asked["path"], recorded_server);
        let path = path.as_str().expect("a path");
        if path == "/v1/projects" {
            continue;
        }
        if place == RENAMED_BEFORE {
            server
                .rename(check_of(SHOP, RETAIL[0]), "Analyst version")
                .await;
        }
        let key = asked["headers"]["authorization"].as_str();
        let is_first = key == Some("Bearer <key:alpha>");
        let caller = operator_of(if is_first { &acme } else { &other });
        let method = asked["method"].as_str().and_then(|name| name.parse().ok());
        let body = asked["body"].get("json").cloned();
        let method: Method = method.expect("a method");
        let (status, answer) = server.guarded(&caller, method, path, body).await;
        assert_eq!(
            status.as_u16(),
            answered["status"],
            "{place} {path}: {answer}"
        );
        let old = here(&answered["body"]["json"], recorded_server);
        if status.is_success() {
            assert_eq!(by_id(answer), by_id(old), "{place} {path}");
        } else if old["message"] == "Project not found." {
            assert_eq!(
                answer["message"], "Project was not found.",
                "{place} {path}"
            );
        } else if old["message"].is_string() {
            assert_eq!(answer["message"], old["message"], "{place} {path}");
        }
        compared += 1;
    }
    assert_eq!(compared, 15);
    assert!(server.host.jobs().is_empty(), "nothing was measured");
}

#[tokio::test]
async fn the_packs_of_a_project_say_which_are_made_for_it() {
    let server = shops().await;
    for (id, fits) in [(SHOP, [true, false]), (TIENDA, [false, true])] {
        let path = format!("/v1/projects/{id}/packs");
        let (status, packs) = server.send(Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{packs}");
        let found = packs.as_array().expect("a list").iter();
        let found: Vec<_> = found
            .map(|pack| json!([pack["id"], pack["count"], pack["compatible"]]))
            .collect();
        let expected = [
            json!(["retail-discovery", 3, fits[0]]),
            json!(["search-es", 2, fits[1]]),
        ];
        assert_eq!(found, expected);
    }
}

/// The made-up supplier of the other tests has none of the operations, so the packs would save checks nobody can run.
#[tokio::test]
async fn a_pack_without_its_supplier_is_not_offered() {
    let server = server().await;
    let path = format!("/v1/projects/{PROJECT}/packs");
    let (status, packs) = server.send(Method::GET, &path, None).await;
    assert_eq!((status, packs), (StatusCode::OK, json!([])));
    let path = format!("{path}/retail-discovery");
    let (status, _) = server.send(Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
