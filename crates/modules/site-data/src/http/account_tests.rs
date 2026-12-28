// SPDX-License-Identifier: Apache-2.0
//! Two accounts of one source feed two projects: each connection names its account, and each call reaches it.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_site_source_api::SiteSource;
use ever_pinler_site_source_api::fake::FakeSource;
use serde_json::{Value, json};
use uuid::Uuid;

use super::tests::{COVERING, SHOP_PROJECT, SOURCE, Server, answer_of, request, server_offering};
use crate::SiteDataModule;

/// An account the workspace saved beside its first one.
const SHOP_ACCOUNT: Uuid = Uuid::from_u128(0xacc2);
/// The one property the shop's account reads.
const SHOP_PROPERTY: &str = "https://shop.example.org/";
/// A property only the first account reads.
const FIRST_ONLY: &str = "https://shop.example.org/en/";

/// The made-up source as the shop's account sees it: one property, on the shop's host.
fn shop_account() -> FakeSource {
    let sample = include_str!("../../../../contracts/site-source/fixtures/site.json");
    let mut fixture: Value = serde_json::from_str(sample).expect("json");
    fixture["properties"] = json!([{
        "id": SHOP_PROPERTY,
        "label": "The shop",
        "scope": { "kind": "prefix", "value": SHOP_PROPERTY }
    }]);
    FakeSource::from_file(&fixture.to_string()).expect("the fixture")
}

async fn server() -> Server {
    let shop = shop_account();
    shop.set_today(ever_pinler_site_source_api::Day(
        ever_pinler_test_utils::TEST_NOW.date(),
    ));
    let shop: Arc<dyn SiteSource> = Arc::new(shop);
    let sample = FakeSource::sample().expect("the sample");
    server_offering(sample, None, |host| {
        host.offer_as::<dyn SiteSource>(SHOP_ACCOUNT, shop)
    })
    .await
}

/// A call about the shop's project.
async fn to_shop(
    server: &Server,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let path = format!("/v1/projects/{SHOP_PROJECT}/site-data{path}");
    let sent = request(method, &path, body.as_ref());
    answer_of(
        server
            .host
            .send(&SiteDataModule, Some(&server.owner), sent)
            .await,
    )
    .await
}

fn ids(properties: &Value) -> Vec<&str> {
    let listed = properties["properties"].as_array().expect("a list");
    listed.iter().filter_map(|one| one["id"].as_str()).collect()
}

#[tokio::test]
async fn two_accounts_of_one_source_feed_two_projects() {
    let server = server().await;
    let listed = format!("/sources/{SOURCE}/properties");
    let (status, first) = to_shop(&server, Method::GET, &listed, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&first), [COVERING, FIRST_ONLY], "the first account");
    let asked = format!("{listed}?accountId={SHOP_ACCOUNT}");
    let (status, shop) = to_shop(&server, Method::GET, &asked, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&shop), [SHOP_PROPERTY], "the shop's account");

    let connection = format!("/connections/{SOURCE}");
    let not_its_own = json!({ "property": FIRST_ONLY, "accountId": SHOP_ACCOUNT });
    let (status, refused) = to_shop(&server, Method::PUT, &connection, Some(not_its_own)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    let its_own = json!({ "property": SHOP_PROPERTY, "accountId": SHOP_ACCOUNT });
    let (status, shop) = to_shop(&server, Method::PUT, &connection, Some(its_own)).await;
    assert_eq!(status, StatusCode::OK, "{shop}");
    assert_eq!(shop["accountId"], json!(SHOP_ACCOUNT.to_string()));
    assert_eq!(shop["property"], SHOP_PROPERTY);

    let (status, example) = server.connect(SOURCE, COVERING).await;
    assert_eq!(status, StatusCode::OK, "{example}");
    assert_eq!(example["accountId"], Value::Null, "the first account");

    let unknown = json!({ "property": SHOP_PROPERTY, "accountId": Uuid::from_u128(0xacc3) });
    let (status, refused) = to_shop(&server, Method::PUT, &connection, Some(unknown)).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "an account the workspace never saved"
    );
    assert_eq!(refused["code"], "no_account");
}
