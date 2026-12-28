// SPDX-License-Identifier: Apache-2.0
//! Pages the old cases do not hold: those that are built to take forever, and data cut in the middle of a character.

use std::time::{Duration, Instant};

use ever_pinler_page_text::{ContactKind, ContactPoint, contact_points, published, visible_text};

const PAGE: &str = "https://notes.example.org/best";
/// A page of this kind took minutes without an end; the time is generous for a busy machine.
const SOON: Duration = Duration::from_secs(60);

fn values(points: &[ContactPoint], kind: ContactKind) -> Vec<&str> {
    let of_kind = points.iter().filter(|point| point.kind == kind);
    of_kind.map(|point| point.value.as_str()).collect()
}

#[test]
fn a_page_of_elements_inside_each_other_ends_early() {
    let started = Instant::now();
    let page = format!("<p>Read this.</p>{}", "<div>".repeat(400_000));
    assert_eq!(visible_text(&page), "Read this.");
    assert_eq!(contact_points(&page, PAGE), Vec::new());
    assert!(started.elapsed() < SOON);
}

#[test]
fn a_page_of_marks_that_are_opened_again_and_again_ends_early() {
    let started = Instant::now();
    let marks: Vec<String> = (0..60).map(|size| format!("<font size={size}>")).collect();
    let page = format!(
        "<p>Read this.</p>{}{}",
        marks.concat(),
        "<p>x".repeat(200_000)
    );
    assert!(visible_text(&page).starts_with("Read this."));
    assert!(started.elapsed() < SOON);
}

#[test]
fn a_page_as_deep_as_people_write_them_is_read_to_its_end() {
    let page = format!(
        "{}Deep.{}<p>After.</p>",
        "<div>".repeat(300),
        "</div>".repeat(300)
    );
    assert_eq!(visible_text(&page), "Deep.\n\nAfter.");
}

#[test]
fn a_name_cut_in_the_middle_of_a_character_does_not_hide_the_authors() {
    let page = r#"<script type="application/ld+json">{"@type": "Article", "headline": "Cut \ud83d",
        "author": [{"name": "Zo\u00eb \ud83d\udc87"}, {"name": "Ana \udc87"}]}</script>"#;
    let points = contact_points(page, PAGE);
    assert_eq!(
        values(&points, ContactKind::Author),
        ["Zoë 💇", "Ana \u{fffd}"]
    );
}

#[test]
fn the_first_authors_of_the_data_are_the_ones_that_stay() {
    let page = r#"<script type="application/ld+json">{"zeta": {"@type": "Article", "author": "Zoe"},
        "beta": {"@type": "Article", "author": "Ben"}, "alpha": {"@type": "Article", "author": "Ann"},
        "gamma": {"@type": "Article", "author": "Gil"}}</script>"#;
    let points = contact_points(page, PAGE);
    assert_eq!(values(&points, ContactKind::Author), ["Zoe", "Ben", "Ann"]);
}

#[test]
fn a_link_that_leads_nowhere_is_no_contact_page() {
    let page =
        r#"<a>Contact</a> <a name="contact">Contact us</a> <a href="/about">Get in touch</a>"#;
    let points = contact_points(page, PAGE);
    assert_eq!(
        values(&points, ContactKind::ContactPage),
        ["https://notes.example.org/about"]
    );
}

#[test]
fn the_addresses_of_a_page_are_found_without_an_address_of_the_page() {
    let page = r#"<a href="/contact">Contact</a> <p>Write to desk@notes.example.org.</p>"#;
    let points = contact_points(page, "no address");
    assert_eq!(points.len(), 1);
    assert_eq!(
        values(&points, ContactKind::Email),
        ["desk@notes.example.org"]
    );
}

#[test]
fn a_page_says_when_it_was_published_in_one_of_three_places() {
    let head = r#"<meta property="article:published_time" content="2026-02-10T09:30:00Z">"#;
    let data = r#"<script type="application/ld+json">{"@graph": [{"@type": "Product", "datePublished": "2020-01-01"},
        {"@type": "BlogPosting", "datePublished": "2026-02-11"}]}</script>"#;
    let marked = r#"<time datetime="2026-01-01">x</time><time itemprop="datePublished" datetime="2026-02-12">y</time>"#;
    let says = |page: &str| published(page).unwrap_or_default();
    assert_eq!(
        says(&format!("{head}{data}{marked}")),
        "2026-02-10T09:30:00Z"
    );
    assert_eq!(says(&format!("{data}{marked}")), "2026-02-11");
    assert_eq!(says(marked), "2026-02-12");
    assert_eq!(published("<p>Yesterday.</p>"), None);
}
