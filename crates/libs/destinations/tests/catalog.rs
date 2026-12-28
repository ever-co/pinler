// SPDX-License-Identifier: Apache-2.0
//! The fields the catalog added after the old reader: they are read, checked and kept.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use ever_pinler_destination_api::{FormText, Method, Playbook, Prepared};
use ever_pinler_destinations::check::{Issue, parse_playbook, read_playbook};
use ever_pinler_destinations::{EntryProfile, FactSource, PrepareInput, prepare_submission};
use ever_pinler_submissions_api::ProductKind;
use serde_json::{Value, json};
use time::macros::datetime;

fn launch_site() -> Value {
    json!({
        "schemaVersion": 1,
        "id": "platform:launch-example",
        "revision": 1,
        "kind": "launch-platform",
        "name": "Launch Example",
        "url": "https://launch.example.com",
        "topics": ["software"],
        "accepts": ["saas", "developer-tool"],
        "operator": { "id": "example-media", "name": "Example Media" },
        "method": "agent-api",
        "automation": "prepared",
        "agents": [
            { "kind": "rest", "docs": "https://launch.example.com/docs/api", "url": "https://api.launch.example.com/v1", "auth": "api-key", "draftOnly": true },
            { "kind": "mcp", "docs": "https://launch.example.com/docs/mcp" }
        ],
        "form": {
            "url": "https://launch.example.com/submit",
            "host": "forms.example.net",
            "botCheck": true,
            "fields": [{ "name": "tagline", "max": 60 }, { "name": "description", "min": 30, "max": 260 }]
        },
        "signIn": { "required": true, "providers": ["github", "email"] },
        "steps": [{ "kind": "karma", "count": 10 }],
        "plans": [
            { "name": "Free", "price": 0, "linkKind": "not-followed" },
            { "name": "Featured", "price": 49, "currency": "USD", "period": "once", "from": true, "linkKind": "followed" }
        ],
        "linkKind": "followed-if",
        "backlink": { "required": "free-route", "kind": "badge", "where": "homepage", "checkAfterDays": 30 },
        "launch": { "kind": "queue", "cohort": "week" },
        "eligibility": [
            { "fact": "site.domainAgeDays", "min": 30, "reason": "The site is at least 30 days old." },
            { "fact": "site.domainRating", "route": "paid", "min": 10, "reason": "Paid listings need a rating of 10." }
        ],
        "policy": { "generatedText": "disclose" },
        "cost": "freemium",
        "review": { "days": 5, "unit": "business-days", "source": "https://launch.example.com/faq", "readAt": "2026-12-01" },
        "verifiedAt": "2026-12-01"
    })
}

fn refusals(value: &Value) -> Vec<String> {
    let issues = parse_playbook(value).expect_err("a refusal");
    issues.iter().map(Issue::line).collect()
}

#[test]
fn every_added_field_is_read_and_kept() {
    let read = parse_playbook(&launch_site()).expect("a playbook");
    assert_eq!(read["agents"][0]["draftOnly"], true);
    assert_eq!(read["backlink"]["checkAfterDays"], 30);
    let playbook = read_playbook(&launch_site()).expect("a playbook");
    assert_eq!(playbook.method, Method::AgentApi);
    assert_eq!(
        playbook.operator.as_ref().map(|one| one.id.as_str()),
        Some("example-media")
    );
    assert_eq!(playbook.plans.as_ref().map(Vec::len), Some(2));
}

#[test]
fn an_agent_route_comes_with_its_routes_and_the_person_confirms_it() {
    let playbook = read_playbook(&launch_site()).expect("a playbook");
    let profile = EntryProfile {
        name: "Pg Bridge".to_owned(),
        summary: "Query PostgreSQL from any client.".to_owned(),
        description: "A server.".to_owned(),
        website_url: Some("https://pg-bridge.example.com".to_owned()),
        repository_url: None,
        license: None,
    };
    let facts = FactSource::default();
    let input = PrepareInput {
        playbook: &playbook,
        profile: &profile,
        kind: ProductKind::Saas,
        facts: &facts,
        section: None,
        file: None,
        path_exists: false,
        listed_in_search: false,
        entry: None,
        description: None,
        now: datetime!(2026-12-21 09:00 UTC),
    };
    let prepared = prepare_submission(&input).expect("a prepared change");
    let routes = prepared
        .change
        .agent
        .expect("the routes for an agent")
        .routes;
    assert_eq!(routes.len(), 2);
    assert!(routes[0].draft_only);
    assert_eq!(prepared.change.automation.as_str(), "prepared");
}

#[test]
fn the_added_fields_have_their_rules() {
    let mut without_routes = launch_site();
    without_routes
        .as_object_mut()
        .map(|one| one.remove("agents"));
    assert_eq!(
        refusals(&without_routes),
        [" An agent destination names its routes."]
    );
    let mut field_without_limit = launch_site();
    field_without_limit["form"]["fields"][0] = json!({ "name": "tagline" });
    assert_eq!(
        refusals(&field_without_limit),
        ["form.fields.0 A form field gives min or max."]
    );
    let mut automatic = launch_site();
    automatic["automation"] = json!("automatic");
    assert_eq!(
        refusals(&automatic),
        [" Only pull request and registry routes can be automatic."]
    );
    let mut unknown = launch_site();
    unknown["backlink"]["where"] = json!("sidebar");
    let expected =
        "backlink.where Invalid option: expected one of \"homepage\"|\"footer\"|\"any-page\"";
    assert_eq!(refusals(&unknown), [expected]);
    let mut no_day = launch_site();
    no_day["review"]["readAt"] = json!("2026-02-30");
    assert_eq!(
        refusals(&no_day),
        ["review.readAt Give a day that exists, as YYYY-MM-DD."]
    );
}

fn prepared_for(
    playbook: &Playbook,
    summary: &str,
    entry: Option<&str>,
    description: Option<&str>,
) -> Prepared {
    let profile = EntryProfile {
        name: "Harbor Menu".to_owned(),
        summary: summary.to_owned(),
        description: "Menus, prices and opening hours of a cafe as JSON.".to_owned(),
        website_url: Some("https://harbor-menu.example.com".to_owned()),
        repository_url: None,
        license: None,
    };
    let facts = FactSource::default();
    let input = PrepareInput {
        playbook,
        profile: &profile,
        kind: ProductKind::Saas,
        facts: &facts,
        section: None,
        file: None,
        path_exists: false,
        listed_in_search: false,
        entry,
        description,
        now: datetime!(2026-12-21 09:00 UTC),
    };
    prepare_submission(&input).expect("a prepared change")
}

fn field(name: &str, text: Option<&str>, min: Option<u32>, max: Option<u32>) -> FormText {
    FormText {
        name: name.to_owned(),
        text: text.map(str::to_owned),
        min,
        max,
    }
}

#[test]
fn a_form_gets_the_words_of_each_field_in_the_length_it_publishes() {
    let playbook = read_playbook(&launch_site()).expect("a playbook");
    let long = "Harbor Menu serves the menu, prices and opening hours of every cafe as JSON.";
    let prepared = prepared_for(&playbook, long, None, None);
    let messages: Vec<&str> = prepared
        .problems
        .iter()
        .map(|problem| problem.message.as_str())
        .collect();
    assert!(
        messages.contains(&"This form takes a tagline up to 60 characters. Write a shorter summary for this destination before approving it."),
        "{messages:?}"
    );
    let description = "Menus, prices and opening hours of a cafe as JSON.";
    let form = prepared.change.form.expect("the form");
    assert_eq!(
        form.fields,
        [
            field("tagline", Some(long), None, Some(60)),
            field("description", Some(description), Some(30), Some(260)),
        ]
    );
    assert_eq!(prepared.change.description, None);

    let own = "Every menu of a cafe on one page, read by its own staff and by delivery apps alike.";
    let prepared = prepared_for(&playbook, long, Some("Cafe menus as JSON."), Some(own));
    let form = prepared.change.form.expect("the form");
    assert_eq!(
        form.fields,
        [
            field("tagline", Some("Cafe menus as JSON."), None, Some(60)),
            field("description", Some(own), Some(30), Some(260)),
        ]
    );
    assert_eq!(prepared.change.description.as_deref(), Some(own));
    assert_eq!(
        prepared.change.summary.as_deref(),
        Some("Cafe menus as JSON.")
    );
    let too_long = "A cafe menu. ".repeat(21);
    let prepared = prepared_for(
        &playbook,
        "Cafe menus as JSON.",
        None,
        Some(too_long.trim()),
    );
    let messages: Vec<&str> = prepared
        .problems
        .iter()
        .map(|problem| problem.message.as_str())
        .collect();
    assert!(
        messages.contains(&"This form takes a description up to 260 characters. Write a shorter description for this destination before approving it."),
        "{messages:?}"
    );
}

#[test]
fn a_destination_without_a_form_keeps_the_profile_description() {
    let mut no_form = launch_site();
    no_form.as_object_mut().map(|one| one.remove("form"));
    no_form["method"] = json!("agent-api");
    let playbook = read_playbook(&no_form).expect("a playbook");
    let prepared = prepared_for(&playbook, "Cafe menus as JSON.", None, Some("Own words."));
    assert_eq!(prepared.change.description, None);
    assert_eq!(prepared.change.form, None);
}

#[test]
fn a_field_the_person_writes_on_the_form_has_no_words() {
    let mut site = launch_site();
    site["form"]["fields"] = json!([{ "name": "name", "max": 8 }, { "name": "story", "min": 50 }]);
    let playbook = read_playbook(&site).expect("a playbook");
    let prepared = prepared_for(&playbook, "Cafe menus as JSON.", None, None);
    let form = prepared.change.form.expect("the form");
    assert_eq!(
        form.fields,
        [
            field("name", Some("Harbor Menu"), None, Some(8)),
            field("story", None, Some(50), None),
        ]
    );
    let messages: Vec<&str> = prepared
        .problems
        .iter()
        .map(|problem| problem.message.as_str())
        .collect();
    assert!(
        messages.contains(&"This form takes a name up to 8 characters. Shorten the product name in the profile before approving it."),
        "{messages:?}"
    );
}
