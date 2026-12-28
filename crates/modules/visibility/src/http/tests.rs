// SPDX-License-Identifier: Apache-2.0
//! What somebody who calls the operations gets, against the tables and a project service without a database.

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_answer_engine_api::AnswerEngine;
use ever_pinler_answer_history_api::AnswerHistory;
use ever_pinler_core::name::PluginId;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_model_api::ModelChat;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_projects_api::Projects;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId};
use ever_pinler_research_api::Research;
use ever_pinler_research_api::testing::FakeResearch;
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};

use crate::VisibilityModule;
use model::RecordedModel;

mod answers;
mod asking;
mod attempts;
mod branded;
mod breakdown;
mod ceilings;
mod changes;
mod channels;
mod comments;
mod communities;
mod days;
mod deletion;
mod engines;
mod extras;
mod feed;
mod figures_service;
mod found;
mod gaps;
mod hints;
mod imports;
mod judge;
mod labels;
mod load;
mod model;
mod notices;
mod overview;
mod pages;
mod pause;
mod personas;
mod prompts;
mod reading;
mod refusals;
mod retention;
mod route_test;
mod run;
mod sampling;
mod searches;
mod setup;
mod slow;
mod sources;
mod spend;
mod statements;
mod suggestions;
mod sweep;
mod tone;
mod trend;
mod variants;
mod volume;
mod watching;
mod weeks;
mod workspaces;
mod wrapped;
use crate::tables::days::stale_day;
use crate::tables::judged::verdict;
use crate::tables::setup::notice as notice_row;
use crate::tables::setup::pause as pause_row;
use crate::tables::setup::retention as retention_row;
use crate::tables::tests::{Setup, add_answers, add_judged_answer, add_setup, database};
use crate::tables::work::deletion as deletion_row;
use crate::tables::work::{import, rebuild, setup_run};

struct Server {
    database: TestDatabase,
    host: TestHost,
    project: Uuid,
    owner: Principal,
    setup: Setup,
    /// The writing model, with recorded answers to set-up research.
    model: RecordedModel,
}

/// A project of the first workspace with one stored answer, its brand row without its company, nothing queued and no set-up research.
async fn server() -> Server {
    server_with(include_str!("../../fixtures/setup-research.json")).await
}

/// The same, with these recorded answers of the writing model.
async fn server_with(recorded: &str) -> Server {
    built(
        recorded,
        |_, _| None,
        Arc::new(engines::RoutesOnly::recorded()),
        None,
    )
    .await
}

/// The same, with keyword research in the workspace: its file written for the project and the workspace it is given.
async fn server_with_research(research: impl FnOnce(Uuid, &str) -> String) -> Server {
    let recorded = include_str!("../../fixtures/setup-research.json");
    let research = |project, workspace: &str| Some(research(project, workspace));
    built(
        recorded,
        research,
        Arc::new(engines::RoutesOnly::recorded()),
        None,
    )
    .await
}

/// The same, with this answer engine offered by the test, and a model chosen that reads each answer.
async fn server_with_engine(engine: Arc<dyn AnswerEngine>) -> Server {
    let recorded = include_str!("../../fixtures/setup-research.json");
    let server = built(recorded, |_, _| None, engine, None).await;
    server.judged_by_its_model().await;
    server
}

/// The same, with this source of answers asked before switched on in the workspace.
async fn server_with_history(history: Arc<dyn AnswerHistory>) -> Server {
    let recorded = include_str!("../../fixtures/setup-research.json");
    let engine = Arc::new(engines::RoutesOnly::recorded());
    built(recorded, |_, _| None, engine, Some(history)).await
}

/// How the plugin of the recorded model stands in the list of a workspace.
fn writing_model() -> Manifest {
    Manifest::plugin(
        PluginId::from_static("ever.model.fake"),
        "Recorded answers",
        "Writes what was recorded.",
        Version::new(0, 1, 0),
    )
    .provides::<dyn ModelChat>()
}

async fn built(
    recorded: &str,
    research: impl FnOnce(Uuid, &str) -> Option<String>,
    engine: Arc<dyn AnswerEngine>,
    history: Option<Arc<dyn AnswerHistory>>,
) -> Server {
    let database = database().await;
    let [acme, _] = two_workspaces();
    let scope = TenantScope::for_workspace(acme.id);
    let txn = database
        .app()
        .await
        .tenant_txn(&scope)
        .await
        .expect("a transaction");
    let setup = add_setup(&txn).await.expect("a set-up");
    add_answers(&txn, &setup).await.expect("answers");
    let queue = rebuild::Entity::delete_many().exec(txn.conn()).await;
    queue.expect("an empty queue");
    let runs = setup_run::Entity::delete_many().exec(txn.conn()).await;
    runs.expect("no research yet");
    let imports = import::Entity::delete_many().exec(txn.conn()).await;
    imports.expect("no import yet");
    let pauses = pause_row::Entity::delete_many().exec(txn.conn()).await;
    pauses.expect("tracked, not paused");
    let deletions = deletion_row::Entity::delete_many().exec(txn.conn()).await;
    deletions.expect("never deleted");
    let kept = retention_row::Entity::delete_many().exec(txn.conn()).await;
    kept.expect("kept as long as the workspace says");
    let notices = notice_row::Entity::delete_many().exec(txn.conn()).await;
    notices.expect("told of nothing");
    let stale = stale_day::Entity::delete_many().exec(txn.conn()).await;
    stale.expect("every day counted");
    txn.commit().await.expect("committed");
    let projects = FakeProjects::new(Arc::new(FakeIdentity::new()));
    projects.add(Project {
        id: ProjectId::from(setup.project),
        workspace_id: acme.id,
        name: "Acme".to_owned(),
        domain: "acme.example.com".to_owned(),
        market: "US".to_owned(),
        language: "en".to_owned(),
        created_at: TEST_NOW,
    });
    let model = RecordedModel::from_file(recorded);
    let mut host = TestHost::new(database.app().await)
        .offer::<dyn Projects>(Arc::new(projects))
        .offer::<dyn ModelChat>(Arc::new(model.clone()))
        .plugin::<dyn ModelChat>(writing_model(), Arc::new(model.clone()))
        .offer::<dyn AnswerEngine>(engine);
    if let Some(file) = research(setup.project, &acme.id.to_string()) {
        let fake = FakeResearch::from_file(&file).expect("a research file");
        host = host.offer::<dyn Research>(Arc::new(fake));
    }
    if let Some(history) = history {
        host = host.offer::<dyn AnswerHistory>(history);
    }
    Server {
        database,
        host,
        project: setup.project,
        owner: operator_of(&acme),
        setup,
        model,
    }
}

impl Server {
    async fn send(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let path = format!("/v1/projects/{}/visibility{path}", self.project);
        let request = Request::builder().method(method).uri(path);
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        };
        let answer = self
            .host
            .send(&VisibilityModule, Some(caller), request.expect("a request"))
            .await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 100_000).await.expect("a body");
        let value = if body.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&body).expect("json")
        };
        (status, value)
    }

    /// Stores one more answer of the first workspace, naming each company.
    async fn judged_answer(&self, companies: &[Uuid]) -> Uuid {
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let txn = self
            .database
            .app()
            .await
            .tenant_txn(&scope)
            .await
            .expect("a transaction");
        let answer = add_judged_answer(&txn, &self.setup, companies)
            .await
            .expect("an answer");
        txn.commit().await.expect("committed");
        answer
    }

    async fn verdicts(&self) -> Vec<verdict::Model> {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        verdict::Entity::find()
            .all(txn.conn())
            .await
            .expect("verdicts")
    }

    async fn rebuilds(&self) -> Vec<rebuild::Model> {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        rebuild::Entity::find()
            .all(txn.conn())
            .await
            .expect("rebuilds")
    }
}

fn the_brand() -> Value {
    json!({
        "name": "Acme Booking",
        "website": "https://www.Acme.example.com/salons/",
        "otherNames": ["Acme", "ACME booking", "Acmé"],
        "domains": [{ "domain": "social.example.com/acme", "kind": "social" }],
    })
}

#[tokio::test]
async fn a_brand_is_set_and_its_answers_are_read_again() {
    let server = server().await;
    let owner = &server.owner;
    let (status, none) = server.send(owner, Method::GET, "/brand", None).await;
    assert_eq!(
        (status, none["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("brand_not_set"))
    );

    let (status, saved) = server
        .send(owner, Method::PUT, "/brand", Some(the_brand()))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["website"], "acme.example.com/salons");
    assert_eq!(saved["judgeMode"], "model");
    assert_eq!(saved["revision"], 1);
    assert_eq!(saved["company"]["name"], "Acme Booking");
    assert_eq!(
        saved["company"]["otherNames"],
        json!(["Acme"]),
        "one key stands once"
    );
    let domains = json!([
        { "domain": "acme.example.com", "kind": "site" },
        { "domain": "social.example.com/acme", "kind": "social" },
    ]);
    assert_eq!(saved["company"]["domains"], domains);
    let queued = server.rebuilds().await;
    assert_eq!(queued.len(), 1, "the one stored answer");
    assert_eq!(
        (queued[0].priority, queued[0].stamp),
        (1, 1),
        "a recent answer first"
    );

    let (_, again) = server
        .send(owner, Method::PUT, "/brand", Some(the_brand()))
        .await;
    assert_eq!(
        again["revision"], 1,
        "the same names and domains read nothing again"
    );
    let (status, read) = server.send(owner, Method::GET, "/brand", None).await;
    assert_eq!((status, &read), (StatusCode::OK, &again));

    let mut renamed = the_brand();
    renamed["otherNames"] = json!(["Acme Salons"]);
    let (_, renamed) = server
        .send(owner, Method::PUT, "/brand", Some(renamed))
        .await;
    assert_eq!(renamed["revision"], 2);
    let queued = server.rebuilds().await;
    assert_eq!(
        (queued.len(), queued[0].stamp),
        (1, 2),
        "one row per answer, with the last stamp"
    );
}

#[tokio::test]
async fn a_brand_is_refused_with_a_sentence_for_each_mistake() {
    let server = server().await;
    let cases = [
        (
            json!({ "name": "Acme", "website": "localhost" }),
            "invalid_website",
        ),
        (
            json!({ "name": "&&", "website": "acme.example.com" }),
            "invalid_names",
        ),
        (
            json!({ "name": "Acme", "website": "acme.example.com", "judgeMode": "guess" }),
            "invalid_judge_mode",
        ),
        (
            json!({ "name": "Acme", "website": "acme.example.com", "otherNames": vec!["Acme"; 51] }),
            "invalid_names",
        ),
    ];
    for (input, code) in cases {
        let (status, refused) = server
            .send(&server.owner, Method::PUT, "/brand", Some(input))
            .await;
        assert_eq!(
            (status, refused["code"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some(code))
        );
    }
}

#[tokio::test]
async fn a_brand_is_not_saved_over_what_another_person_changed() {
    let server = server().await;
    let owner = &server.owner;
    let save = async |revision: i64, others: Value| {
        let mut brand = the_brand();
        brand["otherNames"] = others;
        brand["revision"] = json!(revision);
        server.send(owner, Method::PUT, "/brand", Some(brand)).await
    };
    let (status, first) = save(0, json!(["Acme"])).await;
    assert_eq!((status, &first["revision"]), (StatusCode::OK, &json!(1)));
    let refusal = |(status, answer): (StatusCode, Value)| {
        assert_eq!(status, StatusCode::CONFLICT, "{answer}");
        assert_eq!(answer["code"], "brand_changed");
    };
    refusal(save(0, json!([])).await);

    let merged = server.competitor("Birch Studio").await;
    let body = json!({ "into": first["company"]["id"], "merged": [merged] });
    let path = "/companies/merge";
    let (status, _) = server.send(owner, Method::POST, path, Some(body)).await;
    assert!(status.is_success());
    refusal(save(1, json!(["Acme"])).await);
    let (_, read) = server.send(owner, Method::GET, "/brand", None).await;
    assert_eq!(read["revision"], 2, "the merge changed the brand");
    let kept = json!(["Acme", "Birch Studio"]);
    assert_eq!(read["company"]["otherNames"], kept, "nothing was lost");
    let mut described = the_brand();
    described["otherNames"] = kept;
    described["description"] = json!("Books salons");
    described["revision"] = json!(2);
    let (status, saved) = server
        .send(owner, Method::PUT, "/brand", Some(described))
        .await;
    assert_eq!((status, &saved["revision"]), (StatusCode::OK, &json!(3)));
}

#[tokio::test]
async fn a_competitor_keeps_its_id_when_renamed_and_goes_when_removed() {
    let server = server().await;
    let owner = &server.owner;
    let cedar = json!({ "name": "Cedar Salon", "domains": [{ "domain": "cedar.example.com" }] });
    let (status, added) = server
        .send(owner, Method::POST, "/companies", Some(cedar))
        .await;
    assert_eq!(status, StatusCode::OK, "{added}");
    assert_eq!(added["kind"], "competitor");
    let id = added["id"].as_str().expect("an id").to_owned();

    let renamed = json!({ "id": id, "name": "Cedar Studio", "otherNames": ["Cedar Salon"] });
    let (_, renamed) = server
        .send(owner, Method::POST, "/companies", Some(renamed))
        .await;
    assert_eq!(
        (renamed["id"].as_str(), &renamed["name"]),
        (Some(id.as_str()), &json!("Cedar Studio"))
    );
    let (_, listed) = server.send(owner, Method::GET, "/companies", None).await;
    let names: Vec<&str> = listed
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|one| one["name"].as_str())
        .collect();
    assert_eq!(names.len(), 2, "{listed}");
    assert!(names.contains(&"Cedar Studio") && names.contains(&"Birch Schedule"));

    let path = format!("/companies/{id}");
    let (status, _) = server.send(owner, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, gone) = server.send(owner, Method::DELETE, &path, None).await;
    assert_eq!(
        (status, gone["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("company_not_found"))
    );
}

#[tokio::test]
async fn a_domain_belongs_to_one_company_of_a_project() {
    let server = server().await;
    let owner = &server.owner;
    let (status, _) = server
        .send(owner, Method::PUT, "/brand", Some(the_brand()))
        .await;
    assert_eq!(status, StatusCode::OK);
    let copy = json!({ "name": "Copycat", "domains": [{ "domain": "www.acme.example.com" }] });
    let (status, refused) = server
        .send(owner, Method::POST, "/companies", Some(copy))
        .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::CONFLICT, Some("domain_taken"))
    );
}

#[tokio::test]
async fn another_workspace_sees_no_project() {
    let server = server().await;
    let stranger = operator_of(&two_workspaces()[1]);
    for (method, path) in [(Method::GET, "/brand"), (Method::GET, "/companies")] {
        let (status, _) = server.send(&stranger, method, path, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _) = server
        .send(&stranger, Method::PUT, "/brand", Some(the_brand()))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(server.rebuilds().await.len(), 0);
}

#[tokio::test]
async fn a_merge_adds_the_history_of_the_merged_competitor() {
    let server = server().await;
    let owner = &server.owner;
    let birch = server.setup.company;
    let cedar = json!({ "name": "Cedar Salon", "otherNames": ["Birch"], "domains": [{ "domain": "cedar.example.com" }] });
    let (_, cedar) = server
        .send(owner, Method::POST, "/companies", Some(cedar))
        .await;
    let cedar: Uuid = cedar["id"]
        .as_str()
        .expect("an id")
        .parse()
        .expect("a uuid");
    let both = server.judged_answer(&[birch, cedar]).await;
    let only_cedar = server.judged_answer(&[cedar]).await;

    let merge = json!({ "into": birch, "merged": [cedar] });
    let (status, kept) = server
        .send(owner, Method::POST, "/companies/merge", Some(merge.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    assert_eq!(kept["name"], "Birch Schedule");
    assert_eq!(
        kept["otherNames"],
        json!(["Birch", "Cedar Salon"]),
        "a name both had stands once"
    );
    assert_eq!(
        kept["domains"],
        json!([
            { "domain": "birch.example.com", "kind": "site" },
            { "domain": "cedar.example.com", "kind": "site" },
        ])
    );
    let mut judged: Vec<(Uuid, Uuid)> = server
        .verdicts()
        .await
        .iter()
        .map(|one| (one.answer_id, one.company_id))
        .collect();
    judged.retain(|(answer, _)| [both, only_cedar].contains(answer));
    judged.sort();
    let mut expected = vec![(both, birch), (only_cedar, birch)];
    expected.sort();
    assert_eq!(
        judged, expected,
        "the history of both, one verdict per answer"
    );
    let queued = server.rebuilds().await;
    assert_eq!(queued.len(), 3, "every stored answer is read again");
    assert!(queued.iter().all(|one| one.reason == "merged"));

    let (_, listed) = server.send(owner, Method::GET, "/companies", None).await;
    assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");
    let (status, _) = server
        .send(owner, Method::POST, "/companies/merge", Some(merge))
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a merged competitor is no longer there"
    );
    let itself = json!({ "into": birch, "merged": [birch] });
    let (status, refused) = server
        .send(owner, Method::POST, "/companies/merge", Some(itself))
        .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("invalid_merge"))
    );
}
