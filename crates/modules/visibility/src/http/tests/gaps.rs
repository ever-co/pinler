// SPDX-License-Identifier: Apache-2.0
//! A prompt is a gap while its answers cite a competitor and never the brand.

use axum::http::{Method, StatusCode};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::ActiveValue::Set;
use sea_orm::{ActiveModelTrait as _, EntityTrait as _};
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use super::feed::THEIR_SITE;
use super::imports::{DAYS, first_day};
use super::{Server, server, the_brand};
use crate::tables::days::day_domain;
use crate::tables::setup::company_domain;
use crate::tables::tests::{Row, a_prompt};

const SOURCE: &str = "reviews.example.com";
/// A site of the competitor every test project has.
const RIVAL_SITE: &str = "birch.example.com";
const OWN_SITE: &str = "acme-help.example.com";

impl Server {
    async fn gaps(&self, query: &str) -> (StatusCode, Value) {
        let last = first_day().date() + Duration::days(DAYS - 1);
        let path = format!("/gaps?to={last}&days=30{query}");
        self.send(&self.owner, Method::GET, &path, None).await
    }

    /// The gaps of the last seven days.
    async fn gaps_of_the_week(&self, query: &str) -> Value {
        let path = format!("/gaps?days=7{query}");
        let (status, found) = self.send(&self.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        found
    }

    /// Adds a prompt, as a variant of another one when it is given.
    async fn prompt_about(&self, text: &str, parent: Option<Uuid>) -> Uuid {
        let txn = self.txn().await;
        let mut prompt = a_prompt(&Row::of(&txn, self.project));
        prompt.text = Set(text.to_owned());
        prompt.text_key = Set(text.to_lowercase());
        prompt.parent_id = Set(parent);
        let prompt = prompt.insert(txn.conn()).await.expect("a prompt");
        txn.commit().await.expect("committed");
        prompt.id
    }

    /// Counts so many answers of today to a prompt in a country, each with one page of this domain.
    async fn cited_today(&self, prompt: Uuid, country: &str, domain: &str, answers: i32) {
        let txn = self.txn().await;
        let row = Row::of(&txn, self.project);
        let day = day_domain::ActiveModel {
            id: Set(row.id),
            workspace_id: Set(row.workspace),
            project_id: Set(row.project),
            day: Set(TEST_NOW.date()),
            prompt_id: Set(prompt),
            engine_id: Set(self.setup.engine),
            country: Set(country.to_owned()),
            domain: Set(domain.to_owned()),
            kind: Set(None),
            citations: Set(answers),
            answers: Set(answers),
            place_sum: Set(i64::from(answers)),
            answers_naming_brand: Set(0),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        };
        day.insert(txn.conn()).await.expect("a counted day");
        txn.commit().await.expect("committed");
    }
}

#[tokio::test]
async fn the_list_goes_on_after_a_gap_that_closed_between_two_pages() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    let mut asked = Vec::new();
    // Of two alike the older prompt stands first, whatever its text.
    for (text, answers) in [("First", 5), ("Third", 3), ("Second", 3)] {
        let prompt = server.prompt_about(text, None).await;
        server.cited_today(prompt, "US", RIVAL_SITE, answers).await;
        asked.push(prompt);
    }
    let mut listed = Vec::new();
    let mut cursor = String::new();
    for all in [3, 3, 2] {
        let query = format!("&limit=1&cursor={cursor}");
        let page = server.gaps_of_the_week(&query).await;
        assert_eq!(page["all"], all, "{page}");
        listed.push(page["gaps"][0]["promptId"].clone());
        page["next"]
            .as_str()
            .unwrap_or_default()
            .clone_into(&mut cursor);
        if listed.len() == 2 {
            server.cited_today(asked[1], "US", OWN_SITE, 1).await;
            let marked = server.mark(OWN_SITE, Some(brand)).await;
            assert_eq!(marked.0, StatusCode::NO_CONTENT);
        }
    }
    assert_eq!(json!(listed), json!(asked), "each once");
    assert_eq!(cursor, "", "the last page");
}

#[tokio::test]
async fn a_gap_holds_its_variants_and_nothing_outside_the_filter_or_the_project() {
    let server = server().await;
    let brand = server.brand_company(the_brand()).await;
    server.add_second_project().await;
    let marked = server.mark(THEIR_SITE, Some(server.setup.company)).await;
    assert_eq!(marked.0, StatusCode::NO_CONTENT);
    let english = server.prompt_about("Booking app for a salon", None).await;
    let german = server
        .prompt_about("Terminbuchung im Salon", Some(english))
        .await;
    server.cited_today(english, "US", RIVAL_SITE, 2).await;
    server.cited_today(german, "DE", RIVAL_SITE, 1).await;
    let open = server.gaps_of_the_week("").await;
    assert_eq!(open["all"], 1, "the other project has its own: {open}");
    assert_eq!(open["gaps"][0]["promptId"], json!(english));
    assert_eq!(open["gaps"][0]["citations"], 3, "with its variant: {open}");

    server.cited_today(german, "DE", OWN_SITE, 1).await;
    let marked = server.mark(OWN_SITE, Some(brand)).await;
    assert_eq!(marked.0, StatusCode::NO_CONTENT);
    let closed = server.gaps_of_the_week("").await;
    assert_eq!(closed["all"], 0, "an answer to the variant cites the brand");
    let there = server.gaps_of_the_week("&countries=US").await;
    assert_eq!(there["all"], 1, "nobody there cites the brand: {there}");
    assert_eq!(there["gaps"][0]["citations"], 2);
}

#[tokio::test]
async fn a_prompt_is_a_gap_once_a_cited_domain_is_a_competitors_and_closes_when_it_is_the_brands() {
    let (server, brand) = Server::ninety_days_counted().await;
    let txn = server.txn().await;
    let gone = company_domain::Entity::delete_many().exec(txn.conn()).await;
    gone.expect("no company has a domain yet");
    txn.commit().await.expect("committed");
    let (_, none) = server.gaps("").await;
    assert_eq!(none["gaps"], json!([]), "nobody tracked is cited");
    assert_eq!(none["competitorsHaveDomains"], false, "{none}");

    let last = first_day().date() + Duration::days(DAYS - 1);
    let sources = server.sources(&format!("?to={last}&days=30")).await;
    let owners = sources["owners"].as_array().cloned().unwrap_or_default();
    let rival = owners.iter().find(|one| one["own"] == false);
    let rival = rival.expect("a competitor")["id"].clone();
    let rival: Uuid = serde_json::from_value(rival).expect("an id");
    assert_eq!(
        server.mark(SOURCE, Some(rival)).await.0,
        StatusCode::NO_CONTENT
    );
    let (_, open) = server.gaps("").await;
    assert_eq!(
        (&open["all"], &open["competitorsHaveDomains"]),
        (&json!(1), &json!(true))
    );
    let gap = &open["gaps"][0];
    assert_eq!(gap["citations"], 30, "{open}");
    assert_eq!(gap["companies"][0]["id"], json!(rival));
    assert_eq!(gap["domains"], json!([SOURCE]));
    assert_eq!(open["next"], Value::Null);

    assert_eq!(
        server.mark(SOURCE, Some(brand)).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        server.gaps("").await.1["all"],
        0,
        "the brand is cited there now"
    );
    let bare = format!("&cursor={brand}");
    for query in ["&limit=0", "&limit=101", "&cursor=nothing", &bare] {
        assert_eq!(
            server.gaps(query).await.0,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{query}"
        );
    }
}
