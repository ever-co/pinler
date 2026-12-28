// SPDX-License-Identifier: Apache-2.0
//! Every rule against what the old one answered.

use ever_pinler_golden_cases::{GoldenError, cases, check};
use ever_pinler_text_rules::limits::buyer_questions as limits;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::product::{Product, ProductTerms, host_of_site, present};
use super::questions::{Known, question_input, question_text, suggest_questions, unique_questions};
use super::reading::page_findings;

/// The members of an old project and profile that name the product.
#[derive(Deserialize)]
struct OldProject {
    name: String,
    domain: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldProfile {
    name: String,
    website_url: Option<String>,
    repository_url: Option<String>,
}

fn product<'a>(project: &'a OldProject, profile: Option<&'a OldProfile>) -> Product<'a> {
    Product {
        project_name: &project.name,
        domain: &project.domain,
        name: profile.map(|profile| profile.name.as_str()),
        website: profile.and_then(|profile| profile.website_url.as_deref()),
        repository: profile.and_then(|profile| profile.repository_url.as_deref()),
    }
}

#[test]
fn a_question_is_one_line() -> Result<(), GoldenError> {
    check(cases!("mentions/question-text"), |(text,): (String,)| {
        question_text(&text)
    })
}

#[test]
fn questions_that_differ_only_in_wording_are_kept_once() -> Result<(), GoldenError> {
    check(
        cases!("mentions/unique-questions"),
        |(list,): (Vec<String>,)| unique_questions(&list),
    )
}

#[test]
fn suggestions_come_from_what_the_project_knows() -> Result<(), GoldenError> {
    check(cases!("mentions/suggest-questions"), |(known,): (Known,)| {
        suggest_questions(&known)
    })
}

#[test]
fn the_limits_of_questions_are_the_old_ones() -> Result<(), GoldenError> {
    check(cases!("mentions/question-limits"), |_: [Value; 0]| {
        json!({
            "questions": limits::QUESTIONS, "questionLength": limits::QUESTION_LENGTH,
            "competitors": limits::COMPETITORS, "suggestions": limits::SUGGESTIONS,
            "defaultSuggestions": limits::DEFAULT_SUGGESTIONS
        })
    })
}

#[test]
fn a_route_is_asked_with_the_question_and_who_competes() -> Result<(), GoldenError> {
    type Input = (Map<String, Value>, String, String, Vec<String>);
    check(
        cases!("mentions/question-input"),
        |(options, question, brand, competitors): Input| {
            question_input(&options, &question, &brand, &competitors)
        },
    )
}

#[test]
fn the_product_is_known_by_its_names_and_sites() -> Result<(), GoldenError> {
    check(
        cases!("mentions/brand-terms"),
        |(project, profile): (OldProject, Option<OldProfile>)| {
            product(&project, profile.as_ref()).brand_terms()
        },
    )?;
    check(
        cases!("mentions/product-terms"),
        |(project, profile): (OldProject, Option<OldProfile>)| {
            product(&project, profile.as_ref()).terms()
        },
    )?;
    check(
        cases!("mentions/present"),
        |(values,): (Vec<Option<String>>,)| present(values),
    )?;
    check(
        cases!("mentions/site-host-of"),
        |(address,): (Option<String>,)| address.as_deref().and_then(host_of_site),
    )
}

#[test]
fn a_page_is_read_for_the_product_and_its_competitors() -> Result<(), GoldenError> {
    check(
        cases!("mentions/page-findings"),
        |(html, page, terms, competitors): (String, String, ProductTerms, Vec<String>)| {
            page_findings(&html, &page, &terms, &competitors)
        },
    )
}

#[test]
fn a_page_that_opens_one_element_a_thousand_times_is_read_at_once() {
    let html = "<script>".repeat(200_000) + "<p>Chairbook</p>";
    let terms = ProductTerms {
        name: Some("Chairbook".to_owned()),
        hosts: Vec::new(),
        repository: None,
    };
    let started = std::time::Instant::now();
    let found = page_findings(&html, "https://salon-notes.example.org/", &terms, &[]);
    assert!(found.mentions_product);
    assert!(
        started.elapsed().as_secs() < 5,
        "it took {:?}",
        started.elapsed()
    );
}
