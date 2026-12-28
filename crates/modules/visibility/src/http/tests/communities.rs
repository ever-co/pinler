// SPDX-License-Identifier: Apache-2.0
//! A cited page of a forum lands under its community, whatever the site is called.

use axum::http::{Method, StatusCode};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use serde_json::{Value, json};
use time::Duration;

use super::Server;
use super::imports::{DAYS, first_day};
use crate::tables::answers::citation;

const FORUM: &str = "reviews.example.com";
const SITE: &str = "acme.test";
const TITLE: &str = "Which software do you use?";

impl Server {
    /// Every citation of a domain is of this page of it.
    async fn cite_only(&self, domain: &str, path: &str) {
        let key = format!("{domain}{path}");
        let txn = self.txn().await;
        citation::Entity::update_many()
            .col_expr(citation::Column::Url, Expr::value(format!("https://{key}")))
            .col_expr(citation::Column::PageKey, Expr::value(key))
            .col_expr(citation::Column::Title, Expr::value(TITLE))
            .filter(citation::Column::Domain.eq(domain))
            .exec(txn.conn())
            .await
            .expect("moved");
        txn.commit().await.expect("committed");
    }
}

#[tokio::test]
async fn a_recorded_forum_answer_lands_under_its_community() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let days = format!("?to={last}&days={DAYS}");
    let read = async || -> Value {
        let path = format!("/sources/communities{days}");
        let (status, found) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        found
    };
    let none = json!({
        "citations": 0, "share": 0.0, "allCommunities": 0, "mostCitedOnly": false, "communities": [],
    });
    assert_eq!(read().await, none, "no forum is cited yet");

    server
        .cite_only(FORUM, "/r/Salons/comments/1ab/which_software/")
        .await;
    server.cite_only(SITE, "/c/booking/12").await;
    let sources = server.sources(&days).await;
    let counted = |domain: &str| {
        let rows = sources["domains"].as_array().expect("domains");
        let row = rows.iter().find(|row| row["domain"] == domain);
        row.map_or(Value::Null, |row| row["citations"].clone())
    };
    let found = read().await;
    assert_eq!(found["allCommunities"], 1, "{found}");
    let salons = &found["communities"][0];
    assert_eq!(
        (&salons["site"], &salons["name"], &salons["allThreads"]),
        (&json!(FORUM), &json!("r/salons"), &json!(1)),
        "only a forum has such an address: {found}"
    );
    assert_eq!(salons["citations"], counted(FORUM));
    assert_eq!(
        (
            &salons["threads"][0]["title"],
            &salons["threads"][0]["citations"]
        ),
        (&json!(TITLE), &counted(FORUM))
    );
    let whole = sources["citations"].as_f64().expect("citations");
    let share = salons["share"].as_f64().expect("a share");
    let cited = salons["citations"].as_f64().expect("citations");
    assert!((share - cited / whole).abs() < 1e-9, "{found}");

    // An address any site may have counts once the workspace says that the site is a community.
    let path = format!("/sources/{SITE}/kind");
    let body = json!({ "kind": "community" });
    let (status, said) = server
        .send(&server.owner, Method::PUT, &path, Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
    let found = read().await;
    let rows = found["communities"].as_array().expect("communities");
    let booking = rows.iter().find(|row| row["name"] == "booking");
    let booking = booking.unwrap_or_else(|| panic!("no such community: {found}"));
    assert_eq!(
        (&booking["citations"], &booking["allThreads"]),
        (&counted(SITE), &json!(0)),
        "a list of threads and no thread"
    );
}
