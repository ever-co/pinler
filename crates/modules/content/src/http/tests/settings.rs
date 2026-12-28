// SPDX-License-Identifier: Apache-2.0
//! The settings of the articles, as the old server answered (`tests/golden/api/content-plan.jsonl`).

use ever_pinler_test_utils::operator_of;

use super::*;

const SETTINGS: &str = "settings";

fn defaults(project: ProjectId) -> Value {
    json!({
        "projectId": project.uuid(), "revision": 0, "audience": "", "cover": [], "avoid": [],
        "excludedCompetitors": [], "language": null, "paceCount": 0, "pacePeriod": "week",
        "autopilot": false, "nofollowExternalLinks": false, "followedDomains": [],
        "linkRefreshDays": 0, "linkRefreshDueAt": null, "createdAt": null, "updatedAt": null,
    })
}

/// The defaults with these members changed.
fn changed(project: ProjectId, members: &Value) -> Value {
    let mut settings = defaults(project);
    let members = members.as_object().cloned().unwrap_or_default();
    for (name, value) in members {
        settings[name] = value;
    }
    settings
}

#[tokio::test]
async fn content_settings_keep_a_revision_and_merge_the_fields_sent() {
    let plan = plan().await;
    let read = plan.done(Method::GET, SETTINGS, None).await;
    assert_eq!(read, defaults(plan.project));

    let sent = json!({
        "audience": " Salon owners ", "avoid": [" medical advice "],
        "excludedCompetitors": ["Acme Booking", "acme-booking.example"], "paceCount": 3,
    });
    let first = plan.done(Method::PUT, SETTINGS, Some(sent)).await;
    let kept = json!({
        "revision": 1, "audience": "Salon owners", "avoid": ["medical advice"],
        "excludedCompetitors": ["Acme Booking", "acme-booking.example"], "paceCount": 3,
        "createdAt": NOW, "updatedAt": NOW,
    });
    assert_eq!(first, changed(plan.project, &kept));

    let same = plan.done(Method::PUT, SETTINGS, Some(json!({ "paceCount": 3 })));
    assert_eq!(same.await, first, "nothing changed, so nothing is raised");

    let sent = json!({ "pacePeriod": "day", "language": null });
    let second = plan.done(Method::PUT, SETTINGS, Some(sent)).await;
    let mut expected = first;
    expected["revision"] = json!(2);
    expected["pacePeriod"] = json!("day");
    assert_eq!(second, expected);
    assert_eq!(plan.done(Method::GET, SETTINGS, None).await, second);
}

#[tokio::test]
async fn a_language_is_kept_and_null_follows_the_project_again() {
    let plan = plan().await;
    let sent = json!({ "language": "pt-BR" });
    let saved = plan.done(Method::PUT, SETTINGS, Some(sent)).await;
    assert_eq!(saved["language"], "pt-BR");
    let untouched = json!({ "paceCount": 1, "audience": null });
    let saved = plan.done(Method::PUT, SETTINGS, Some(untouched)).await;
    assert_eq!(
        (&saved["language"], &saved["audience"]),
        (&json!("pt-BR"), &json!(""))
    );
    let sent = json!({ "language": null });
    let saved = plan.done(Method::PUT, SETTINGS, Some(sent)).await;
    assert_eq!(saved["language"], Value::Null);
}

#[tokio::test]
async fn content_settings_keep_the_nofollow_choice_and_the_sites_that_stay_followed() {
    let plan = plan().await;
    let sent = json!({
        "nofollowExternalLinks": true,
        "followedDomains": [" Partner.Example ", "docs.vendor.example"],
    });
    let saved = plan.done(Method::PUT, SETTINGS, Some(sent)).await;
    let followed = json!(["partner.example", "docs.vendor.example"]);
    assert_eq!(saved["nofollowExternalLinks"], true);
    assert_eq!(saved["followedDomains"], followed);
    let sent = json!({ "paceCount": 2 });
    let saved = plan.done(Method::PUT, SETTINGS, Some(sent)).await;
    assert_eq!(saved["revision"], 2);
    assert_eq!(saved["followedDomains"], followed);
}

#[tokio::test]
async fn reading_pages_again_starts_now_and_stops_with_zero() {
    let plan = plan().await;
    let first = plan.done(Method::PUT, SETTINGS, Some(json!({ "linkRefreshDays": 7 })));
    assert_eq!(first.await["linkRefreshDueAt"], NOW);
    plan.server.host.clock().advance(time::Duration::days(1));
    let other = plan.done(Method::PUT, SETTINGS, Some(json!({ "paceCount": 1 })));
    assert_eq!(
        other.await["linkRefreshDueAt"],
        NOW,
        "another change keeps it"
    );
    let longer = plan.done(
        Method::PUT,
        SETTINGS,
        Some(json!({ "linkRefreshDays": 30 })),
    );
    assert_eq!(longer.await["linkRefreshDueAt"], "2026-03-03T09:00:00.000Z");
    let never = plan.done(Method::PUT, SETTINGS, Some(json!({ "linkRefreshDays": 0 })));
    assert_eq!(never.await["linkRefreshDueAt"], Value::Null);
}

#[tokio::test]
async fn settings_that_cannot_be_are_refused_in_the_old_sentences() {
    let plan = plan().await;
    let long = "a".repeat(2001);
    let many = vec!["topic"; 51];
    let topic = "t".repeat(121);
    for (sent, sentence) in [
        (
            json!({ "pacePeriod": "year" }),
            "pacePeriod must be one of the following values: day, week, month",
        ),
        (
            json!({ "paceCount": 101 }),
            "paceCount must not be greater than 100",
        ),
        (
            json!({ "paceCount": -1 }),
            "paceCount must not be less than 0",
        ),
        (json!({ "tone": "warm" }), "property tone should not exist"),
        (
            json!({ "nofollowExternalLinks": "yes" }),
            "nofollowExternalLinks must be a boolean value",
        ),
        (
            json!({ "followedDomains": ["https://partner.example/"] }),
            "Enter each site as a domain name, such as example.org.",
        ),
        (
            json!({ "linkRefreshDays": 14 }),
            "Read the pages again every 7 or 30 days, or 0 for never.",
        ),
        (
            json!({ "audience": long }),
            "audience must be shorter than or equal to 2000 characters",
        ),
        (
            json!({ "cover": many }),
            "cover must contain no more than 50 elements",
        ),
        (
            json!({ "avoid": ["  "] }),
            "each value in avoid must be longer than or equal to 1 and shorter than or equal to 120 characters",
        ),
        (
            json!({ "avoid": [topic] }),
            "each value in avoid must be longer than or equal to 1 and shorter than or equal to 120 characters",
        ),
        (
            json!({ "language": "english" }),
            "language must match /^[a-z]{2,3}(-[A-Z]{2})?$/ regular expression",
        ),
    ] {
        let refused = plan.refusal(Method::PUT, SETTINGS, Some(sent)).await;
        assert_eq!(refused, (400, sentence.to_owned()));
    }
    let read = plan.done(Method::GET, SETTINGS, None).await;
    assert_eq!(read, defaults(plan.project), "a refused save keeps nothing");
}

#[tokio::test]
async fn another_workspace_finds_no_project() {
    let plan = plan().await;
    let [_, birch] = two_workspaces();
    let path = format!("/v1/projects/{}/content/settings", plan.project.uuid());
    let stranger = operator_of(&birch);
    for (method, body) in [
        (Method::GET, None),
        (Method::PUT, Some(json!({ "paceCount": 1 }))),
    ] {
        let (status, answer) = plan.server.send(&stranger, method, &path, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(answer["message"], "Project was not found.");
    }
}
