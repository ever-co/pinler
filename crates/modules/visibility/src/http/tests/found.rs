// SPDX-License-Identifier: Apache-2.0
//! Companies the answers name are listed with their site until the project tracks them.

use axum::http::{Method, StatusCode};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use serde_json::{Value, json};
use time::Duration;

use super::Server;
use super::imports::{DAYS, first_day};
use crate::tables::answers::answer;
use crate::tables::days::day_domain;

impl Server {
    /// Lets every stored answer say this.
    async fn say_everywhere(&self, text: &str) {
        let txn = self.txn().await;
        answer::Entity::update_many()
            .col_expr(answer::Column::Text, Expr::value(text))
            .exec(txn.conn())
            .await
            .expect("the text of every answer");
        txn.commit().await.expect("committed");
    }

    /// Lets every counted citation of a site be one of another.
    async fn cite_instead(&self, site: &str, other: &str) {
        let txn = self.txn().await;
        day_domain::Entity::update_many()
            .col_expr(day_domain::Column::Domain, Expr::value(other))
            .filter(day_domain::Column::Domain.eq(site))
            .exec(txn.conn())
            .await
            .expect("the citations of a site");
        txn.commit().await.expect("committed");
    }
}

#[tokio::test]
async fn a_company_the_answers_name_is_listed_with_its_site_until_it_is_tracked() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let read = async || -> Value {
        let path = format!("/companies/found?to={last}&days=30");
        let (status, found) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        found
    };
    server
        .say_everywhere(
            "1. **Cedar Suite**: a calendar\n2. **Acme Booking**: reminders\n3. **Pricing**: from 20\n4. **Elm Desk**",
        )
        .await;
    assert_eq!(
        read().await["companies"],
        json!([]),
        "nobody cites a site of theirs"
    );
    server
        .cite_instead("reviews.example.com", "help.cedar-suite.example")
        .await;
    let found = read().await;
    let companies = found["companies"].as_array().expect("companies");
    assert_eq!(
        companies.len(),
        1,
        "the brand, a heading and a name without a site are none: {found}"
    );
    assert_eq!(
        (&companies[0]["name"], &companies[0]["site"]),
        (&json!("Cedar Suite"), &json!("cedar-suite.example"))
    );
    assert_eq!(
        (&found["read"], &companies[0]["answers"]),
        (&json!(60), &json!(60))
    );
    let kind = async |kind: Value| {
        let path = "/sources/cedar-suite.example/kind";
        let body = json!({ "kind": kind });
        let (status, _) = server
            .send(&server.owner, Method::PUT, path, Some(body))
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    };
    kind(json!("directory")).await;
    assert_eq!(
        read().await["companies"],
        json!([]),
        "a directory is no company"
    );
    kind(Value::Null).await;
    assert_eq!(read().await["companies"], json!(companies));
    server.competitor("Cedar Suite").await;
    assert_eq!(read().await["companies"], json!([]));
}
