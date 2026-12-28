// SPDX-License-Identifier: Apache-2.0
//! The kinds of sources behind the answers that name a company, and the way to the pages of a domain.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use time::Duration;

use super::Server;
use super::imports::{DAYS, first_day};

#[tokio::test]
async fn the_channels_add_up_to_the_citations_of_the_sources_and_the_flow_to_those_of_its_domain() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let days = format!("?to={last}&days=30");
    let read = async |path: &str| -> Value {
        let path = format!("{path}{days}");
        let (status, found) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        found
    };
    let sources = server.sources(&days).await;
    let found = read("/sources/channels").await;
    assert_eq!(found["all"]["citations"], sources["citations"], "{found}");
    assert_eq!(
        (&found["all"]["kind"], &found["all"]["share"]),
        (&Value::Null, &json!(1.0))
    );
    let companies = found["companies"].as_array().expect("companies");
    assert_eq!(
        (&companies[0]["name"], &companies[0]["own"]),
        (&json!("Acme Booking"), &json!(true))
    );
    assert_eq!(
        found["allCompetitors"],
        json!(companies.len() - 1),
        "{found}"
    );
    let kinds = found["kinds"].as_array().expect("kinds");
    let of = |kinds: &[Value], name: &str| {
        kinds
            .iter()
            .map(|kind| (kind["kind"].clone(), kind[name].clone()))
            .collect::<Vec<_>>()
    };
    let counted = sources["kinds"].as_array().expect("kinds");
    assert_eq!(
        of(kinds, "citations"),
        of(counted, "citations"),
        "the same kinds as the sources"
    );
    // Over all sources a company's share is that of the kinds, each by its weight.
    for at in 0..companies.len() {
        let weighed: f64 = kinds
            .iter()
            .map(|kind| {
                kind["share"].as_f64().unwrap_or(0.0) * kind["named"][at].as_f64().unwrap_or(0.0)
            })
            .sum();
        let all = found["all"]["named"][at].as_f64().expect("a share");
        assert!(
            (weighed - all).abs() < 1e-9,
            "{at}: {weighed} and {all} in {found}"
        );
    }
    assert!(
        found["all"]["named"][0].as_f64() > Some(0.0),
        "answers name the brand: {found}"
    );

    let flow = read("/sources/reviews.example.com/flow").await;
    assert_eq!(flow["citations"], 30, "{flow}");
    let engines = flow["engines"].as_array().expect("engines");
    assert_eq!(engines.len(), 1);
    assert_eq!(engines[0]["route"], "search-overview");
    let section = &flow["sections"][0];
    assert_eq!(
        (&section["section"], &section["byEngine"]),
        (&json!("/"), &json!([30]))
    );
    assert_eq!(section["pages"][0]["citations"], 30);
    let nobody = read("/sources/nobody.example.com/flow").await;
    assert_eq!(
        nobody,
        json!({ "citations": 0, "engines": [], "sections": [], "mostCitedOnly": false })
    );
}
