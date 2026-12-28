// SPDX-License-Identifier: Apache-2.0
//! Headlines suggested from keyword research, as the old server answered (`tests/golden/api/content-plan.jsonl`), and
//! what happens when the research cannot be read.

use super::*;

const SUGGESTIONS: &str = "suggestions";
const KEYWORDS: &str = "01955000-0000-7000-8000-00000000f001";
const GAP: &str = "01955000-0000-7000-8000-00000000f002";

/// A completed run of the project, or one of another project or in another state.
fn run(id: &str, project: &str, capability: &str, status: &str, observations: &Value) -> Value {
    json!({
        "id": id, "project": project, "provider": "keyword-planner", "capability": capability,
        "input": { "query": "salon" }, "series": "4".repeat(64), "status": status,
        "observations": observations, "recommendations": [], "created_at": "2026-03-01T09:00:00Z",
        "started_at": "2026-03-01T09:00:01Z", "completed_at": "2026-03-01T09:00:30Z",
    })
}

/// A plan whose project has this research. The runs name the project they belong to, the first argument being its own.
async fn researched(runs: impl Fn(&str, &str) -> Vec<Value>) -> Plan {
    let own = CountedIds::default().next().to_string();
    let other = "01955000-0000-7000-8000-00000000d00f";
    let [acme, _] = two_workspaces();
    let workspace = acme.id.uuid();
    let research = json!({
        "now": "2026-03-02T09:00:00Z",
        "projects": [
            { "id": own, "workspace": workspace, "domain": "slotwise.example.com" },
            { "id": other, "workspace": workspace, "domain": "other.example.com" },
        ],
        "runs": runs(&own, other),
    });
    let research = FakeResearchData::from_file(&research.to_string());
    let plan = plan_with(Some(research.expect("research"))).await;
    assert_eq!(plan.project.uuid().to_string(), own);
    plan
}

/// The research of the recorded case.
fn recorded(own: &str, other: &str) -> Vec<Value> {
    let keywords = json!([
        { "kind": "keyword", "label": "salon booking software", "value": 900, "details": { "difficulty": 30, "intent": "commercial" } },
        { "kind": "keyword", "label": "how to  reduce no-shows", "value": 400, "details": { "difficulty": 10 } },
        { "kind": "keyword", "label": "acme booking pricing", "value": 5000, "details": { "difficulty": 5 } },
        { "kind": "keyword", "label": "medical advice for stylists", "value": 3000, "details": { "difficulty": 5 } },
        { "kind": "keyword", "label": "salon booking software 2025", "value": 100, "details": { "difficulty": 30 } },
        { "kind": "keyword-suggestion", "label": "salon gift cards", "value": null },
        { "kind": "source", "label": "Seed", "value": 1 },
    ]);
    let gap = json!([
        { "kind": "keyword-gap", "label": "best salon apps", "value": 300, "details": { "difficulty": 20, "competitor": "rival.example", "position": 3 } },
    ]);
    let failed = json!([{ "kind": "keyword", "label": "failed run query", "value": 90_000 }]);
    let of_other = json!([{ "kind": "keyword", "label": "other project query", "value": 90_000 }]);
    let audit = json!([{ "kind": "keyword", "label": "audit query", "value": 90_000 }]);
    let id = |last: u8| format!("01955000-0000-7000-8000-00000000f00{last}");
    vec![
        run(KEYWORDS, own, "keywords", "completed", &keywords),
        run(GAP, own, "keyword-gap", "completed", &gap),
        run(&id(3), own, "keywords", "failed", &failed),
        run(&id(4), other, "keywords", "completed", &of_other),
        run(&id(5), own, "audit", "completed", &audit),
    ]
}

fn worded(suggested: &Value) -> Vec<[&str; 2]> {
    let headlines = suggested["inserted"].as_array().expect("headlines").iter();
    headlines
        .map(|one| ["headline", "slug"].map(|member| one[member].as_str().unwrap_or_default()))
        .collect()
}

#[tokio::test]
async fn suggestions_come_from_keyword_research_best_first_and_never_return() {
    let plan = researched(recorded).await;
    let settings = json!({ "avoid": ["medical advice"], "excludedCompetitors": ["Acme Booking"] });
    plan.done(Method::PUT, "settings", Some(settings)).await;
    let refused = plan.refusal(Method::POST, SUGGESTIONS, Some(json!({ "limit": 51 })));
    assert_eq!(
        refused.await,
        (400, "limit must not be greater than 50".to_owned())
    );

    let first = plan
        .done(Method::POST, SUGGESTIONS, Some(json!({ "limit": 2 })))
        .await;
    let best = json!({
        "id": first["inserted"][0]["id"], "projectId": plan.project.uuid(),
        "headline": "Salon booking software: what to compare before you choose",
        "slug": "salon-booking-software-what-to-compare-before-you-choose", "brief": null,
        "keyword": "salon booking software", "origin": "suggested",
        "evidence": {
            "kind": "keyword", "runId": KEYWORDS, "score": 22.5, "intent": "commercial", "volume": 900,
            "keyword": "salon booking software", "position": null, "competitor": null, "difficulty": 30,
        },
        "source": null, "state": "suggested", "prioritized": false, "scheduledAt": null, "decidedAt": null,
        "createdAt": NOW, "updatedAt": NOW,
    });
    assert_eq!(first["inserted"][0], best);
    let next = &first["inserted"][1];
    assert_eq!(
        (&next["headline"], &next["keyword"]),
        (
            &json!("How to reduce no-shows"),
            &json!("how to reduce no-shows")
        )
    );
    assert_eq!(next["evidence"]["score"], json!(20));
    let summary = json!({ "inserted": 2, "available": 6, "refused": 2, "runs": 2 });
    assert_eq!(first["summary"], summary);

    let decline = format!("headlines/{}/decline", next["id"].as_str().expect("an id"));
    plan.done(Method::POST, &decline, None).await;
    let taken = json!({ "headlines": [{ "headline": "Gift card ideas", "slug": "salon-gift-cards-a-practical-guide" }] });
    plan.done(Method::POST, "headlines", Some(taken)).await;
    let second = plan.done(Method::POST, SUGGESTIONS, None).await;
    let expected = [
        ["Best salon apps, compared", "best-salon-apps-compared"],
        [
            "Salon gift cards: a practical guide",
            "salon-gift-cards-a-practical-guide-2",
        ],
    ];
    assert_eq!(worded(&second), expected);
    let gap = json!({
        "kind": "keyword-gap", "runId": GAP, "score": 15, "intent": null, "volume": 300,
        "keyword": "best salon apps", "position": 3, "competitor": "rival.example", "difficulty": 20,
    });
    assert_eq!(second["inserted"][0]["evidence"], gap);
    let summary = json!({ "inserted": 2, "available": 4, "refused": 2, "runs": 2 });
    assert_eq!(second["summary"], summary);
    let waiting = plan
        .done(Method::GET, "headlines?state=suggested", None)
        .await;
    let scores: Vec<&Value> = waiting
        .as_array()
        .expect("a list")
        .iter()
        .map(|one| &one["evidence"]["score"])
        .collect();
    assert_eq!(
        scores,
        [&json!(22.5), &json!(15), &json!(0.17)],
        "best first"
    );
}

#[tokio::test]
async fn autopilot_puts_suggestions_straight_into_the_queue() {
    let plan = researched(|own, _| {
        let found =
            json!([{ "kind": "keyword", "label": "salon waitlist", "value": 50, "details": {} }]);
        vec![run(KEYWORDS, own, "keywords", "completed", &found)]
    })
    .await;
    plan.done(Method::PUT, "settings", Some(json!({ "autopilot": true })))
        .await;
    let suggested = plan.done(Method::POST, SUGGESTIONS, Some(json!({}))).await;
    let one = &suggested["inserted"][0];
    assert_eq!(one["headline"], "Salon waitlist: a practical guide");
    assert_eq!(
        (&one["state"], &one["scheduledAt"]),
        (&json!("scheduled"), &json!(NOW))
    );
    assert_eq!(one["evidence"]["score"], json!(0.83));
    let queue = plan.done(Method::GET, "queue", None).await;
    assert_eq!(queue["items"][0]["headline"], one["headline"]);
    assert_eq!(queue["autopilot"], true);
}

#[tokio::test]
async fn a_project_in_another_language_gets_the_query_as_it_is() {
    let plan = researched(|own, _| {
        let found = json!([
            { "kind": "keyword", "label": "как выбрать кофемашину", "value": 50 },
            { "kind": "keyword", "label": "北京咖啡", "value": 40 },
        ]);
        vec![run(KEYWORDS, own, "keywords", "completed", &found)]
    })
    .await;
    plan.done(Method::PUT, "settings", Some(json!({ "language": "ru" })))
        .await;
    let suggested = plan.done(Method::POST, SUGGESTIONS, None).await;
    let expected = [
        ["Как выбрать кофемашину", "kak-vybrat-kofemashinu"],
        ["北京咖啡", "bei-jing-ka-pei"],
    ];
    assert_eq!(worded(&suggested), expected);
}

#[tokio::test]
async fn without_keyword_research_a_person_is_told_what_to_run() {
    let plan = researched(|own, _| {
        let page = json!([{ "kind": "page", "label": "Home", "value": 200 }]);
        vec![run(KEYWORDS, own, "audit", "completed", &page)]
    })
    .await;
    let refused = plan.refusal(Method::POST, SUGGESTIONS, None).await;
    let sentence =
        "Run keyword research or a keyword gap first. Suggestions come from its results.";
    assert_eq!(refused, (409, sentence.to_owned()));
}

#[tokio::test]
async fn research_that_cannot_be_read_is_not_taken_for_none() {
    let plan = plan().await;
    let refused = plan.refusal(Method::POST, SUGGESTIONS, None).await;
    let sentence = "The keyword research of this project could not be read, so nothing was suggested. Try again later.";
    assert_eq!(refused, (503, sentence.to_owned()));
}
