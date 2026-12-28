// SPDX-License-Identifier: Apache-2.0
//! Nobody reaches a project of another workspace: every operation of the module with a project in its path is asked for
//! one, with a request the operation would take for a project of its own.

use ever_pinler_http::Operations;

use super::*;

/// The body an operation needs before it looks for the project.
fn body_of(operation: &str) -> Option<Value> {
    let plan = json!({ "intervalMinutes": 1440 });
    match operation {
        "startRun" | "priceResearch" | "estimateCost" => Some(measure(1, "espresso beans")),
        "createBrief" => Some(json!({ "runId": Uuid::from_u128(1) })),
        "createSchedule" => {
            let mut body = measure(1, "espresso beans");
            body["intervalMinutes"] = plan["intervalMinutes"].clone();
            Some(body)
        }
        "scheduleWatch" => Some(plan),
        "updateSchedule" => Some(json!({ "enabled": false })),
        "applyResearchPack" => Some(json!({ "revision": 1 })),
        "saveKeywordRankWatch" => Some(json!({ "providerId": "made-up-serp" })),
        "saveWatch" => {
            let mut body = measure(1, "espresso beans");
            body["kind"] = json!("keyword");
            body["name"] = json!("Espresso");
            Some(body)
        }
        "updateAction" => Some(json!({ "status": "dismissed" })),
        _ => None,
    }
}

/// The address of an operation for the project of the other workspace, with made-up ids for whatever else it names.
fn address_of(operation: &str, path: &str) -> String {
    let project = ELSEWHERE.to_string();
    let record = Uuid::from_u128(1).to_string();
    let filled = path
        .replace("{id}", &project)
        .replace("{index}", "0")
        .replace("{packId}", "retail-discovery");
    let filled = [
        "{runId}",
        "{baselineId}",
        "{itemId}",
        "{scheduleId}",
        "{actionId}",
    ]
    .iter()
    .fold(filled, |path, name| path.replace(name, &record));
    assert!(!filled.contains('{'), "{filled}");
    if operation == "compareAnswerCohorts" {
        return format!(
            "{filled}?baselineFrom=2026-09-01&baselineTo=2026-09-07&currentFrom=2026-09-08&currentTo=2026-09-14"
        );
    }
    filled
}

#[tokio::test]
async fn no_operation_reaches_a_project_of_another_workspace() {
    let server = server().await;
    let (_, document, _) = ResearchModule.router().into_parts();
    let declared = Operations::of(&document, None);
    let of_projects = declared
        .iter()
        .filter(|one| one.path.starts_with("/v1/projects/{id}"));
    let mut asked = 0;
    for one in of_projects {
        let path = address_of(&one.id, &one.path);
        let owner = server.owner.clone();
        let answer = server.guarded(&owner, one.method.clone(), &path, body_of(&one.id));
        let (status, answer) = answer.await;
        assert_eq!(
            (status, answer["message"].as_str()),
            (StatusCode::NOT_FOUND, Some("Project was not found.")),
            "{}",
            one.id
        );
        asked += 1;
    }
    assert_eq!(asked, declared.iter().count());
    assert_eq!(server.host.jobs(), Vec::new(), "nothing starts");
}
