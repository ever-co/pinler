// SPDX-License-Identifier: Apache-2.0
//! The projects and classified answers of the old reports, made from what the old routes answered.
//!
//! The recorded reads that take every bucket and hold at most 20 answers per group show every classified answer of a
//! project, with all its fields. So the answers the stand-in of the research data gives are exactly the ones the old
//! reports read, and the routes can be asked again over them.

use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId};
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use serde_json::{Map, Value, json};
use uuid::Uuid;

/// The recorded files, from the folder of this crate.
pub const WORLD: &str = include_str!("../../../../../tests/golden/reports/reports-world.json");
pub const ROUTES: &str = include_str!("../../../../../tests/golden/reports/routes-reports.json");
pub const MORE: &str = include_str!("../../../../../tests/golden/reports/more-definitions.json");
pub const DEFINITIONS: &str = include_str!("../../../../../tests/golden/reports/definitions.json");

/// A made-up project of `acme` with four questions of topic gaps, for the contract suite.
pub const GAPS: Uuid = Uuid::from_u128(0x6a95);
/// The project of an agency, and another site of it.
pub const AGENCY: Uuid = Uuid::from_u128(0xa6e1);
pub const OTHER_SITE: Uuid = Uuid::from_u128(0xa6e2);
/// The projects of two clients of the agency.
pub const NORTH: Uuid = Uuid::from_u128(0x0127);
pub const SOUTH: Uuid = Uuid::from_u128(0x5027);
/// A made-up project of `acme` without an answer.
pub const QUIET: Uuid = Uuid::from_u128(0x0e17);

fn read(text: &str) -> Value {
    serde_json::from_str(text).expect("a recorded file")
}

/// The workspace of a tenant of the old product: `alpha` is `acme`, `beta` is `birch`.
pub fn workspace_of(tenant: &str) -> usize {
    usize::from(tenant != "alpha")
}

/// A project of a workspace the host made, on the site of the old recording.
pub fn site(id: Uuid, workspace: &Workspace) -> Project {
    Project {
        workspace_id: workspace.id,
        ..project(id, 0, "site.example")
    }
}

fn project(id: Uuid, workspace: usize, domain: &str) -> Project {
    Project {
        id: ProjectId(id),
        workspace_id: two_workspaces()[workspace].id,
        name: domain.to_owned(),
        domain: domain.to_owned(),
        market: "US".to_owned(),
        language: "en".to_owned(),
        created_at: TEST_NOW,
    }
}

/// The projects of the old reports and the two made-up ones.
pub fn projects() -> FakeProjects {
    let projects = FakeProjects::default();
    for old in read(WORLD)["projects"].as_array().expect("projects") {
        let id = old["id"].as_str().expect("an id").parse().expect("an id");
        let workspace = workspace_of(old["tenant"].as_str().expect("a tenant"));
        projects.add(project(
            id,
            workspace,
            old["domain"].as_str().expect("a domain"),
        ));
    }
    projects.add(project(GAPS, 0, "gaps.example.com"));
    projects.add(project(QUIET, 0, "quiet.example.com"));
    projects
}

/// Moves a project of the old reports to the workspace of a tenant.
pub fn move_project(projects: &FakeProjects, name: &str, tenant: &str) {
    let world = read(WORLD);
    let old = world["projects"].as_array().expect("projects");
    let old = old
        .iter()
        .find(|one| one["name"] == name)
        .expect("the project");
    let id = old["id"].as_str().expect("an id").parse().expect("an id");
    projects.add(project(
        id,
        workspace_of(tenant),
        old["domain"].as_str().expect("a domain"),
    ));
}

/// A classified answer as the research data gives it, from a piece of evidence of a group.
fn answer(project: &str, question: &str, evidence: &Value) -> Value {
    json!({
        "run": evidence["runId"],
        "project": project,
        "provider": evidence["providerId"],
        "recorded_at": evidence["recordedAt"],
        "position": evidence["answerIndex"],
        "question": question,
        "engine": evidence["engine"],
        "bucket": evidence["bucket"],
        "coverage_position": evidence["coverageIndex"],
        "competing_position": evidence["citationIndex"],
        "competing_host": evidence["citationHost"],
    })
}

/// Every answer of the groups of a recorded read, which shows them all.
fn answers_of(body: &Value, into: &mut Vec<Value>) {
    let project = body["projectId"].as_str().expect("a project");
    for group in body["groups"].as_array().expect("groups") {
        let samples = group["samples"].as_u64().expect("samples");
        let evidence = group["evidence"].as_array().expect("evidence");
        assert_eq!(
            u64::try_from(evidence.len()).expect("a count"),
            samples,
            "every answer is shown"
        );
        let question = group["question"].as_str().expect("a question");
        into.extend(evidence.iter().map(|one| answer(project, question, one)));
    }
}

/// Four questions of topic gaps with 4, 3, 2 and 2 answers, for the contract suite.
fn made_up_gaps(into: &mut Vec<Value>) {
    let project = GAPS.to_string();
    let questions = [
        ("best oat milk", 4),
        ("oat milk near me", 3),
        ("is oat milk healthy", 2),
        ("oat milk brands", 2),
    ];
    let mut run = 0x7000_u128;
    for (question, samples) in questions {
        for sample in 0..samples {
            run += 1;
            into.push(json!({
                "run": Uuid::from_u128(run),
                "project": project,
                "provider": "made-up-answers",
                "recorded_at": format!("2026-03-01T0{sample}:00:00Z"),
                "position": 0,
                "question": question,
                "engine": "engine-a",
                "bucket": "competing-no-owned",
                "competing_position": 1,
                "competing_host": "rival.example.com",
            }));
        }
    }
}

/// One answer of each client that cites a rival, and one of the other site of the agency.
fn answers_of_clients(into: &mut Vec<Value>) {
    for (run, project) in [(0x7100_u128, NORTH), (0x7200, SOUTH), (0x7300, OTHER_SITE)] {
        into.push(json!({
            "run": Uuid::from_u128(run),
            "project": project,
            "provider": "answer-evidence",
            "recorded_at": "2026-03-01T00:00:00Z",
            "position": 0,
            "question": "Private buying question",
            "engine": "Private engine",
            "bucket": "competing-no-owned",
            "competing_position": 1,
            "competing_host": "rival.example",
        }));
    }
}

/// The research data of these projects.
pub fn research() -> FakeResearchData {
    let mut answers = Vec::new();
    for case in read(MORE)["cases"].as_array().expect("cases") {
        let input = &case["input"][0];
        if input["reportId"] == "all-engine" {
            answers_of(&case["output"], &mut answers);
        }
    }
    for case in read(ROUTES)["cases"].as_array().expect("cases") {
        let input = &case["input"][0];
        let path = input["path"].as_str().expect("a path");
        let keys = path.ends_with("/reports/source-availability") && path.contains("9831fdf8");
        if keys
            && input["query"]
                .as_str()
                .is_some_and(|query| query.contains("evidenceLimit=1&offset="))
        {
            answers_of(&case["output"]["body"], &mut answers);
        }
    }
    made_up_gaps(&mut answers);
    answers_of_clients(&mut answers);
    let mut projects: Vec<Value> = Vec::new();
    for old in read(WORLD)["projects"].as_array().expect("projects") {
        let workspace =
            two_workspaces()[workspace_of(old["tenant"].as_str().expect("a tenant"))].id;
        projects.push(json!({ "id": old["id"], "workspace": workspace, "domain": old["domain"] }));
    }
    let mut file = Map::new();
    file.insert("now".to_owned(), json!("2026-06-15T00:00:00Z"));
    file.insert("projects".to_owned(), Value::Array(projects));
    file.insert("runs".to_owned(), json!([]));
    file.insert("classified_answers".to_owned(), Value::Array(answers));
    FakeResearchData::from_file(&Value::Object(file).to_string()).expect("the research data")
}
