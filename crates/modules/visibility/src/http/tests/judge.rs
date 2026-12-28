// SPDX-License-Identifier: Apache-2.0
//! The judge of a project and its report: names alone and why, the model chosen with the brand once it is connected,
//! and the reports kept with the code written into the table of the installation.

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_judge_model::NAMES_VERSION;
use ever_pinler_judge_model::kept::{Kept, kept};
use sea_orm::ActiveValue::Set;
use sea_orm::ConnectionTrait as _;
use sea_orm::PaginatorTrait as _;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::macros::date;

use super::{Server, server, server_with, the_brand};
use crate::VisibilityModule;
use crate::judge_reports::{keep, task};
use crate::migrations::JUDGES_AS_BEFORE;
use crate::tables::setup::brand;
use crate::tables::work::judge_report;

impl Server {
    async fn judge_report(&self) -> Value {
        let (status, read) = self
            .send(&self.owner, Method::GET, "/judge-report", None)
            .await;
        assert_eq!(status, StatusCode::OK, "{read}");
        read
    }

    async fn keep_reports(&self) {
        let cx = self.host.context(&VisibilityModule);
        task().handler.run(&cx).await.expect("the turn of the task");
    }

    /// Points the judge of the brand at an account of the model the workspace has not connected.
    async fn judge_through_another_account(&self) {
        let txn = self.txn().await;
        let row = brand::Entity::find()
            .filter(brand::Column::ProjectId.eq(self.project))
            .one(txn.conn())
            .await
            .expect("the brand")
            .expect("a brand");
        let mut row: brand::ActiveModel = row.into();
        row.judge_connection_id = Set(Some(SystemIds.next()));
        row.update(txn.conn()).await.expect("the judge moved");
        txn.commit().await.expect("committed");
    }

    async fn reports_kept(&self) -> u64 {
        let app = self.database.app().await;
        let txn = app.plain_txn().await.expect("a transaction");
        let rows = judge_report::Entity::find().count(txn.conn()).await;
        rows.expect("the reports")
    }
}

/// The names of the figures of a report, with whether each meets its target.
fn figures(report: &Value) -> Vec<(String, bool)> {
    let listed = report["figures"].as_array().cloned().unwrap_or_default();
    listed
        .iter()
        .map(|figure| {
            let name = figure["name"].as_str().unwrap_or_default().to_owned();
            (name, figure["met"].as_bool().unwrap_or_default())
        })
        .collect()
}

#[tokio::test]
async fn names_rule_without_a_set_up_and_their_report_shows_once_kept() {
    let server = server().await;
    server.brand_company(the_brand()).await;
    let before = server.judge_report().await;
    assert_eq!(
        before,
        json!({
            "judgedBy": "names",
            "namesBecause": "no_model",
            "model": null,
            "version": NAMES_VERSION,
            "report": null,
        }),
        "no report before the task wrote the kept ones"
    );

    server.keep_reports().await;
    server.keep_reports().await;
    let listed = u64::try_from(kept().len()).expect("a count");
    assert_eq!(server.reports_kept().await, listed, "each kept report once");
    let read = server.judge_report().await;
    let report = &read["report"];
    assert_eq!(report["setVersion"], "set-1");
    assert_eq!(report["measuredAt"], "2026-12-22T00:00:00.000Z");
    assert_eq!(
        (report["answers"].clone(), report["met"].clone()),
        (json!(100), json!(false))
    );
    assert_eq!(
        figures(report),
        [
            ("stateAccuracy".to_owned(), false),
            ("mentionsFound".to_owned(), true),
            ("falseMentions".to_owned(), false),
            ("recommendedF1".to_owned(), false),
            ("toneExact".to_owned(), false),
            ("oppositeTones".to_owned(), true),
            ("passageHolds".to_owned(), false),
            ("worstLanguage".to_owned(), false),
        ]
    );
    let languages: Vec<&str> = report["languages"]
        .as_array()
        .map_or_default(|all| all.iter().filter_map(|one| one["key"].as_str()).collect());
    assert_eq!(
        languages,
        ["de", "en", "es", "fr", "ja", "ko", "pt", "th", "zh"]
    );
    let states = &report["states"];
    assert_eq!(
        states[0],
        json!({ "key": "knows_nothing", "right": 0, "total": 14 }),
        "names alone never tell that an engine knows nothing"
    );
}

#[tokio::test]
async fn the_chosen_model_rules_once_connected_and_shows_its_own_report() {
    let server = server_with(r#"{"answers": []}"#).await;
    server.brand_company(the_brand()).await;
    server.judged_by_its_model().await;
    let read = server.judge_report().await;
    let version = read["version"].as_str().unwrap_or_default().to_owned();
    assert!(version.starts_with("model-"), "{version}");
    assert_eq!(
        (
            &read["judgedBy"],
            &read["namesBecause"],
            &read["model"],
            &read["report"]
        ),
        (
            &json!("model"),
            &Value::Null,
            &json!("made-up-model-1"),
            &Value::Null
        ),
        "a model version not measured yet has no report"
    );

    let mut measured = kept().into_iter().next().expect("a kept report");
    measured.report.judge_version.clone_from(&version);
    measured.report.by_name_only = false;
    let run = Kept {
        report: measured.report,
        measured_on: date!(2026 - 12 - 23),
    };
    let cx = server.host.context(&VisibilityModule);
    keep(&cx, &[run]).await.expect("kept");
    let read = server.judge_report().await;
    assert_eq!(read["report"]["measuredAt"], "2026-12-23T00:00:00.000Z");
    assert_eq!(read["version"], version.as_str());
}

#[tokio::test]
async fn another_judge_reads_the_stored_answers_again() {
    let server = server().await;
    let owner = &server.owner;
    server.brand_company(the_brand()).await;
    server.read_turn().await;
    assert_eq!(server.rebuilds().await.len(), 0, "the one answer is read");
    let save = async |choice: &[(&str, &str)]| {
        let mut brand = the_brand();
        for (field, value) in choice {
            brand[*field] = json!(value);
        }
        server.send(owner, Method::PUT, "/brand", Some(brand)).await
    };

    let model = "made-up-model-1";
    let (status, refused) = save(&[("judgeModel", model)]).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("invalid_model")),
        "nobody knows whose model it is"
    );
    let plugin = ("judgePlugin", "ever.model.fake");
    let (status, chosen) = save(&[plugin, ("judgeModel", model)]).await;
    assert_eq!(status, StatusCode::OK, "{chosen}");
    assert_eq!(
        (&chosen["judgePlugin"], &chosen["judgeModel"]),
        (&json!("ever.model.fake"), &json!(model))
    );
    assert_eq!(chosen["revision"], 2);
    let queued = server.rebuilds().await;
    let reasons: Vec<&str> = queued.iter().map(|one| one.reason.as_str()).collect();
    assert_eq!(reasons, ["judge_changed"]);
    let labels = server.host.jobs();
    let mut labels = labels.iter().map(|job| job.kind.as_str());
    assert!(labels.any(|kind| kind == "label-prompts"));

    let (_, kept) = save(&[]).await;
    assert_eq!(
        (&kept["judgeModel"], &kept["revision"]),
        (&json!(model), &json!(2)),
        "a save that names no model keeps the one that stands"
    );
    let (_, names) = save(&[("judgeMode", "names")]).await;
    assert_eq!(names["revision"], 3);
    let (_, trend) = server.send(owner, Method::GET, "/trend?days=1", None).await;
    let changed = trend["points"][0]["changed"].as_array();
    assert!(
        changed.is_some_and(|all| all.contains(&json!("judge"))),
        "{trend}"
    );
}

#[tokio::test]
async fn a_draft_never_changes_who_judges() {
    let server = server_with(r#"{"answers": []}"#).await;
    server.brand_company(the_brand()).await;
    server.drafted_by("a-larger-model").await;
    let read = server.judge_report().await;
    assert_eq!(
        (&read["judgedBy"], &read["namesBecause"]),
        (&json!("names"), &json!("no_model")),
        "a draft chooses no judge"
    );
    server.judged_by_its_model().await;
    server.drafted_by("a-larger-model").await;
    let read = server.judge_report().await;
    assert_eq!(read["model"], "made-up-model-1");
}

#[tokio::test]
async fn a_project_from_before_keeps_the_model_of_its_last_draft() {
    let server = server().await;
    let owner = &server.owner;
    server.brand_company(the_brand()).await;
    server.drafted_by("the-model-of-the-draft").await;
    let later = json!({ "model": "ever.model.fake", "modelName": "never-answered" });
    let (status, _) = server
        .send(owner, Method::POST, "/setup", Some(later))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let txn = server.database.owner().await.txn().await;
    let txn = txn.expect("a transaction");
    let filled = txn.conn().execute_unprepared(JUDGES_AS_BEFORE).await;
    filled.expect("the statement of the migration");
    txn.commit().await.expect("committed");
    let (_, brand) = server.send(owner, Method::GET, "/brand", None).await;
    assert_eq!(
        (&brand["judgePlugin"], &brand["judgeModel"]),
        (&json!("ever.model.fake"), &json!("the-model-of-the-draft"))
    );
}

#[tokio::test]
async fn names_rule_when_the_brand_chose_them_or_the_model_is_not_connected() {
    let server = server_with(r#"{"answers": []}"#).await;
    let mut brand = the_brand();
    brand["judgeMode"] = json!("names");
    server.brand_company(brand).await;
    server.judged_by_its_model().await;
    let chosen = server.judge_report().await;
    assert_eq!(
        (
            &chosen["judgedBy"],
            &chosen["namesBecause"],
            &chosen["model"]
        ),
        (&json!("names"), &json!("chosen"), &json!("made-up-model-1"))
    );

    let elsewhere = server_with(r#"{"answers": []}"#).await;
    elsewhere.brand_company(the_brand()).await;
    elsewhere.judged_by_its_model().await;
    elsewhere.judge_through_another_account().await;
    let read = elsewhere.judge_report().await;
    assert_eq!(
        (&read["judgedBy"], &read["namesBecause"], &read["version"]),
        (
            &json!("names"),
            &json!("not_connected"),
            &json!(NAMES_VERSION)
        )
    );
}
