// SPDX-License-Identifier: Apache-2.0
//! What the engines read: the counts equal the stored citations, a mark changes the numbers of the past at once, and
//! the stored answers are read again for it.

use axum::http::{Method, StatusCode};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Query;
use serde_json::{Value, json};
use time::Duration;

use super::imports::{DAYS, first_day};
use super::{Server, server, the_brand};
use crate::reading::READ;
use crate::tables::answers::{answer, citation};
use crate::tables::kinds::MentionState;

const SOURCE: &str = "reviews.example.com";

impl Server {
    pub(super) async fn sources(&self, query: &str) -> Value {
        let path = format!("/sources{query}");
        let (status, found) = self.send(&self.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        found
    }

    pub(super) async fn mark(&self, domain: &str, company: Option<Uuid>) -> (StatusCode, Value) {
        let body = json!({ "companyId": company });
        let path = format!("/sources/{domain}");
        self.send(&self.owner, Method::PUT, &path, Some(body)).await
    }
}

/// The row of a domain.
fn of(view: &Value, domain: &str) -> Value {
    let rows = view["domains"].as_array().cloned().unwrap_or_default();
    let row = rows.into_iter().find(|row| row["domain"] == domain);
    row.unwrap_or_else(|| panic!("{domain} is not cited: {view}"))
}

#[tokio::test]
async fn the_sources_count_what_the_answers_cite_and_a_mark_changes_last_month_at_once() {
    let (server, brand) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let all = format!("?to={last}&days={DAYS}");
    let txn = server.txn().await;
    let imported = Query::select()
        .column(answer::Column::Id)
        .from(answer::Entity)
        .and_where(answer::Column::SlotId.is_null())
        .to_owned();
    let stored = citation::Entity::find()
        .filter(citation::Column::ProjectId.eq(server.project))
        .filter(citation::Column::AnswerId.in_subquery(imported))
        .count(txn.conn())
        .await
        .expect("citations");
    drop(txn);
    let found = server.sources(&all).await;
    assert_eq!(found["citations"], stored);
    assert_eq!(of(&found, SOURCE)["citations"], 90, "{found}");
    assert_eq!(of(&found, SOURCE)["place"], 1.0);
    assert_eq!(of(&found, SOURCE)["company"], Value::Null);
    assert_eq!(found["ownShare"]["part"], 0);

    let month = format!("?to={last}&days=30");
    let (status, said) = server.mark(SOURCE, Some(brand)).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
    let marked = server.sources(&month).await;
    assert_eq!(of(&marked, SOURCE)["own"], true);
    assert_eq!(marked["ownShare"]["part"], of(&marked, SOURCE)["citations"]);
    assert_eq!(
        marked["ownShare"]["before"], marked["ownShare"]["value"],
        "the month before changed too"
    );
    let cited = &marked["citedAnswers"];
    assert_eq!((&cited["part"], &cited["whole"]), (&json!(30), &json!(60)));
    let (status, _) = server.mark(SOURCE, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(server.sources(&month).await["ownShare"]["part"], 0);

    let path = format!("/sources/{SOURCE}/pages{all}");
    let (_, pages) = server.send(&server.owner, Method::GET, &path, None).await;
    let page = &pages["pages"][0];
    assert_eq!(pages["pages"].as_array().map(Vec::len), Some(1), "{pages}");
    assert_eq!(page["url"], "https://reviews.example.com/salon-apps");
    assert_eq!(page["title"], "Salon apps compared");
    assert_eq!(
        (&page["citations"], &page["prompts"]),
        (&json!(90), &json!(1))
    );
}

#[tokio::test]
async fn a_mark_has_the_stored_answers_read_again_as_one_may_name_a_company_by_its_domain_alone() {
    let server = server().await;
    let rival = server.setup.company;
    let desk = "salon-desk.example.org";
    let text = format!("Most salons book on {desk}, which takes deposits.");
    let last_month = TEST_NOW - Duration::days(40);
    let stored = server.store_answers(&[text], last_month).await;
    server.read_turn().await;
    let state = async || -> Vec<MentionState> {
        let read = server.verdicts().await.into_iter();
        let here = read.filter(|one| one.answer_id == stored[0] && one.company_id == rival);
        here.map(|one| one.state).collect()
    };
    assert_eq!(state().await, [MentionState::NotNamed]);
    assert!(server.queued(READ.as_str()).is_empty(), "nothing waits");

    for (company, expected) in [
        (Some(rival), MentionState::Named),
        (None, MentionState::NotNamed),
    ] {
        let (status, said) = server.mark(desk, company).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
        assert!(server.queued(READ.as_str()).contains(&server.project));
        assert_eq!(server.rebuilds().await.len(), 2, "every stored answer");
        // The answers of the last 30 days come first, the older ones in the turn after.
        for _ in 0..2 {
            server.read_turn().await;
        }
        assert_eq!(state().await, [expected]);
        assert_eq!(server.mark(desk, company).await.0, StatusCode::NO_CONTENT);
        assert_eq!(server.rebuilds().await.len(), 0, "nothing changed");
    }

    let acme = server.brand_company(the_brand()).await;
    for (company, revision) in [(Some(acme), 2), (Some(rival), 3), (None, 3)] {
        assert_eq!(server.mark(desk, company).await.0, StatusCode::NO_CONTENT);
        let (_, brand) = server
            .send(&server.owner, Method::GET, "/brand", None)
            .await;
        assert_eq!(
            brand["revision"], revision,
            "it goes up as the brand wins or loses a domain"
        );
    }
}

#[tokio::test]
async fn the_site_of_the_brand_stays_its_own_and_only_tracked_companies_get_a_domain() {
    let (server, brand) = Server::ninety_days_counted().await;
    for (domain, company, status, code) in [
        ("acme.example.com", None, StatusCode::CONFLICT, "own_site"),
        (
            SOURCE,
            Some(Uuid::nil()),
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        (
            "no%20domain",
            Some(brand),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_domain",
        ),
    ] {
        let (said, refused) = server.mark(domain, company).await;
        assert_eq!(
            (said, refused["code"].as_str()),
            (status, Some(code)),
            "{domain}: {refused}"
        );
    }
}

#[tokio::test]
async fn the_website_of_the_brand_stays_its_own_where_the_project_names_another() {
    let server = server().await;
    let rival = server.setup.company;
    let mut brand = the_brand();
    brand["website"] = json!("https://acme.example.org");
    server.brand_company(brand).await;
    for company in [Some(rival), None] {
        let (status, refused) = server.mark("acme.example.org", company).await;
        assert_eq!(
            (status, refused["code"].as_str()),
            (StatusCode::CONFLICT, Some("own_site")),
            "{refused}"
        );
    }
}

#[tokio::test]
async fn a_domain_below_one_of_a_company_is_nobodys_only_once_that_one_is() {
    let (server, brand) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let days = format!("?to={last}&days=30");
    let (status, refused) = server.mark("example.com%2Fsalons", Some(brand)).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("invalid_domain")),
        "a page would mark the whole site: {refused}"
    );
    let (status, said) = server.mark("example.com", Some(brand)).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
    assert_eq!(
        of(&server.sources(&days).await, SOURCE)["own"],
        true,
        "the names below it too"
    );

    let (status, refused) = server.mark(SOURCE, None).await;
    assert_eq!(
        (status, &refused["code"], &refused["message"]),
        (
            StatusCode::CONFLICT,
            &json!("owned_above"),
            &json!(
                "reviews.example.com belongs to Acme Booking because example.com does. Pick another company for it, or change example.com first."
            )
        )
    );
    assert_eq!(
        server.mark("example.com", None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(of(&server.sources(&days).await, SOURCE)["own"], false);
}

#[tokio::test]
async fn a_name_below_the_brand_that_is_a_competitors_counts_for_the_brand_in_no_figure() {
    let (server, brand) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let days = format!("?to={last}&days=30");
    let rival = server.setup.company;
    for (domain, company, part) in [("example.com", brand, 30), (SOURCE, rival, 0)] {
        let (status, said) = server.mark(domain, Some(company)).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
        let found = server.sources(&days).await;
        for figure in ["ownShare", "citedAnswers"] {
            assert_eq!(found[figure]["part"], part, "{figure} after {domain}");
        }
        assert_eq!(found["citedAnswers"]["whole"], 60, "{found}");
    }
}

#[tokio::test]
async fn a_kind_of_the_workspace_counts_for_stored_citations_and_the_domains_add_up_to_it() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let days = format!("?to={last}&days=30");
    let kind = async |domain: &str, kind: Value| -> StatusCode {
        let path = format!("/sources/{domain}/kind");
        let body = json!({ "kind": kind });
        server
            .send(&server.owner, Method::PUT, &path, Some(body))
            .await
            .0
    };
    let before = server.sources(&days).await;
    let row = of(&before, SOURCE);
    assert_eq!(
        (&row["kind"], &row["kindSet"]),
        (&json!("directory"), &json!(false)),
        "{row}"
    );

    assert_eq!(
        kind("example.com", json!(" Partner  sites ")).await,
        StatusCode::NO_CONTENT
    );
    let named = server.sources(&days).await;
    let row = of(&named, SOURCE);
    assert_eq!(
        (&row["kind"], &row["kindSet"]),
        (&json!("Partner sites"), &json!(true)),
        "below it too"
    );
    let kinds = named["kinds"].as_array().cloned().unwrap_or_default();
    let sum = |field: &str| {
        kinds
            .iter()
            .filter_map(|one| one[field].as_i64())
            .sum::<i64>()
    };
    assert_eq!(json!(sum("citations")), named["citations"], "{named}");
    assert_eq!(json!(sum("domains")), named["allDomains"]);
    let partner = kinds
        .iter()
        .find(|one| one["kind"] == "Partner sites")
        .expect("the kind");
    assert_eq!(
        (&partner["citations"], &partner["before"]),
        (&json!(30), &json!(30))
    );

    let only = server
        .sources(&format!("{days}&kind=Partner%20sites"))
        .await;
    assert_eq!(only["allDomains"], partner["domains"]);
    let cited = only["domains"].as_array().cloned().unwrap_or_default();
    let of_kind: i64 = cited
        .iter()
        .filter_map(|one| one["citations"].as_i64())
        .sum();
    assert_eq!(
        json!(of_kind),
        partner["citations"],
        "the domains add up to the kind"
    );
    assert_eq!(
        only["citations"], named["citations"],
        "the figures stay those of all"
    );

    assert_eq!(
        kind("example.com", Value::Null).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        of(&server.sources(&days).await, SOURCE)["kind"],
        "directory"
    );
    assert_eq!(
        kind(SOURCE, json!("")).await,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    for domain in ["no%20domain", "example.com%2Fsalons"] {
        assert_eq!(
            kind(domain, json!("news")).await,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{domain}"
        );
    }
    for whose in ["own", "Competitor"] {
        assert_eq!(
            kind(SOURCE, json!(whose)).await,
            StatusCode::UNPROCESSABLE_ENTITY,
            "whose site it is follows from the marks"
        );
    }
}
