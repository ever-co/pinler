// SPDX-License-Identifier: Apache-2.0
//! Product cards and sponsored blocks stand apart from the cited pages, by what they show, whose it is, and for which
//! prompts.

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder, QuerySelect};
use serde_json::{Value, json};
use time::Duration;

use super::Server;
use super::imports::{DAYS, first_day};
use crate::tables::answers::{answer, answer_extra};
use crate::tables::kinds::ExtraKind;

impl Server {
    /// Gives each of the latest answers one such block.
    async fn show_in_latest(&self, most: u64, kind: ExtraKind, title: &str, url: &str) {
        let txn = self.txn().await;
        let latest = answer::Entity::find()
            .filter(answer::Column::SlotId.is_null())
            .order_by_desc(answer::Column::AskedAt)
            .limit(most)
            .all(txn.conn())
            .await
            .expect("answers");
        for one in latest {
            let block = answer_extra::ActiveModel {
                id: Set(SystemIds.next()),
                workspace_id: Set(one.workspace_id),
                project_id: Set(one.project_id),
                answer_id: Set(one.id),
                kind: Set(kind),
                position: Set(7),
                title: Set(title.to_owned()),
                url: Set(Some(url.to_owned())),
                company_id: Set(None),
                price: Set(Some("29 US dollars".to_owned())),
                created_at: Set(TEST_NOW),
                updated_at: Set(TEST_NOW),
            };
            block.insert(txn.conn()).await.expect("a block");
        }
        txn.commit().await.expect("committed");
    }
}

#[tokio::test]
async fn product_cards_and_ads_are_counted_apart_with_their_company_and_prompts() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let read = async |more: &str| -> Value {
        let path = format!("/extras?to={last}&days=30{more}");
        let (status, found) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        found
    };
    let none = json!({ "all": 0, "rows": [], "latestOnly": false });
    let before = read("").await;
    assert_eq!((&before["products"], &before["sponsored"]), (&none, &none));

    server
        .show_in_latest(
            4,
            ExtraKind::Product,
            "Acme Booking for salons",
            "https://shop.example.net/acme",
        )
        .await;
    server
        .show_in_latest(
            3,
            ExtraKind::Sponsored,
            "Better than Acme Booking",
            "https://www.chairs.example.net/?ad=1",
        )
        .await;
    let found = read("").await;
    let product = &found["products"]["rows"][0];
    assert_eq!(found["products"]["all"], 1, "{found}");
    assert_eq!(
        (&product["company"], &product["own"]),
        (&json!("Acme Booking"), &json!(true))
    );
    assert_eq!(
        (&product["answers"], &product["allPrompts"]),
        (&json!(4), &json!(2))
    );
    assert_eq!(product["price"], "29 US dollars");
    let ad = &found["sponsored"]["rows"][0];
    assert_eq!(
        (&ad["site"], &ad["company"]),
        (&json!("chairs.example.net"), &Value::Null),
        "an ad that names the brand is not the brand's: {found}"
    );
    assert_eq!(ad["answers"], 3);

    let one = read("&engines=chat-app").await;
    assert_eq!(one["products"]["rows"][0]["answers"], 2, "{one}");
    let sources = server.sources(&format!("?to={last}&days=30")).await;
    let cited = sources["domains"].to_string();
    assert!(
        !cited.contains("example.net"),
        "an ad is no cited page: {cited}"
    );
}
