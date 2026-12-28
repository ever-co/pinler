// SPDX-License-Identifier: Apache-2.0

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, TestDatabase, broken_rule};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::Module as _;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;

use super::kinds::{CompanyKind, DomainKind, EngineKind, JudgeMode, PromptSource, SetBy};
use super::setup::{
    brand, company, company_domain, company_name, engine, market, persona, prompt, prompt_tag,
    source_kind,
};
use crate::VisibilityModule;

mod answers;

pub(crate) use answers::{add_answers, add_judged_answer};

pub(crate) async fn database() -> TestDatabase {
    TestDatabase::migrated(VisibilityModule.migrations()).await
}

pub(crate) async fn first_workspace(database: &TestDatabase) -> TenantTxn {
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = database.app().await.tenant_txn(&scope).await;
    txn.expect("a transaction")
}

/// What every row carries: a new id, the workspace of the transaction and the times.
pub(crate) struct Row {
    pub(crate) id: Uuid,
    pub(crate) workspace: Uuid,
    pub(crate) project: Uuid,
}

impl Row {
    pub(crate) fn of(txn: &TenantTxn, project: Uuid) -> Self {
        Self {
            id: SystemIds.next(),
            workspace: txn.scope().workspace().uuid(),
            project,
        }
    }
}

pub(crate) fn a_brand(row: &Row) -> brand::ActiveModel {
    brand::ActiveModel {
        id: Set(row.id),
        workspace_id: Set(row.workspace),
        project_id: Set(row.project),
        name: Set("Acme Booking".to_owned()),
        host: Set("acme.example.com".to_owned()),
        scope_path: Set(Some("/salons".to_owned())),
        description: Set(Some("Booking for salons.".to_owned())),
        judge_mode: Set(JudgeMode::Model),
        judge_plugin_id: Set(None),
        judge_model: Set(None),
        judge_connection_id: Set(None),
        retention_months: Set(13),
        revision: Set(0),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

pub(crate) fn a_company(row: &Row) -> company::ActiveModel {
    company::ActiveModel {
        id: Set(row.id),
        workspace_id: Set(row.workspace),
        project_id: Set(row.project),
        kind: Set(CompanyKind::Competitor),
        name: Set("Birch Schedule".to_owned()),
        description: Set(None),
        merged_into: Set(None),
        names_changed_at: Set(None),
        revision: Set(0),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

pub(crate) fn a_prompt(row: &Row) -> prompt::ActiveModel {
    prompt::ActiveModel {
        id: Set(row.id),
        workspace_id: Set(row.workspace),
        project_id: Set(row.project),
        parent_id: Set(None),
        text: Set("Best salon booking app".to_owned()),
        text_key: Set("best salon booking app".to_owned()),
        language: Set("en".to_owned()),
        language_set_by: Set(SetBy::WorkedOut),
        country: Set("US".to_owned()),
        persona_id: Set(None),
        intent: Set(Some("choose".to_owned())),
        intent_set_by: Set(Some(SetBy::WorkedOut)),
        stage: Set(Some("decision".to_owned())),
        stage_set_by: Set(Some(SetBy::Person)),
        branded: Set(false),
        branded_set_by: Set(SetBy::WorkedOut),
        enabled: Set(true),
        source: Set(PromptSource::Person),
        pool_position: Set(None),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

pub(crate) fn an_engine(row: &Row) -> engine::ActiveModel {
    engine::ActiveModel {
        id: Set(row.id),
        workspace_id: Set(row.workspace),
        project_id: Set(row.project),
        engine_key: Set("fake-search".to_owned()),
        plugin_id: Set("ever.answer.fake".to_owned()),
        connection_id: Set(None),
        kind: Set(EngineKind::ModelSearch),
        samples_per_day: Set(3),
        enabled: Set(true),
        paused_until: Set(None),
        sample_micros: Set(None),
        slow: Set(false),
        failures_in_a_row: Set(0),
        failed_at: Set(None),
        late_since: Set(None),
        ceiling_told: Set(None),
        ceiling_told_micros: Set(None),
        imported: Set(false),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

/// The ids of what [`add_setup`] made, for the tables that refer to them.
pub(crate) struct Setup {
    pub(crate) project: Uuid,
    pub(crate) company: Uuid,
    pub(crate) prompt: Uuid,
    pub(crate) engine: Uuid,
}

/// A project set up with one row in every table of the first part.
pub(crate) async fn add_setup(txn: &TenantTxn) -> Result<Setup, DbErr> {
    let conn = txn.conn();
    let project = SystemIds.next();
    let row = || Row::of(txn, project);
    a_brand(&row()).insert(conn).await?;
    let company = a_company(&row()).insert(conn).await?.id;
    let name = row();
    company_name::ActiveModel {
        id: Set(name.id),
        workspace_id: Set(name.workspace),
        project_id: Set(project),
        company_id: Set(company),
        name: Set("Birch".to_owned()),
        name_key: Set("birch".to_owned()),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await?;
    let domain = row();
    company_domain::ActiveModel {
        id: Set(domain.id),
        workspace_id: Set(domain.workspace),
        project_id: Set(project),
        company_id: Set(company),
        domain: Set("birch.example.com".to_owned()),
        kind: Set(DomainKind::Site),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await?;
    let person = row();
    let persona = persona::ActiveModel {
        id: Set(person.id),
        workspace_id: Set(person.workspace),
        project_id: Set(project),
        name: Set("Salon owner".to_owned()),
        role: Set(Some("Owner".to_owned())),
        need: Set(Some("Fewer missed bookings".to_owned())),
        budget: Set(Some("50 US dollars a month".to_owned())),
        place: Set(Some("Austin".to_owned())),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await?
    .id;
    let place = row();
    market::ActiveModel {
        id: Set(place.id),
        workspace_id: Set(place.workspace),
        project_id: Set(project),
        country: Set("US".to_owned()),
        language: Set("en".to_owned()),
        is_default: Set(true),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await?;
    let mut asked = a_prompt(&row());
    asked.persona_id = Set(Some(persona));
    let prompt = asked.insert(conn).await?.id;
    let tag = row();
    prompt_tag::ActiveModel {
        id: Set(tag.id),
        workspace_id: Set(tag.workspace),
        project_id: Set(project),
        prompt_id: Set(prompt),
        tag: Set("salons".to_owned()),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await?;
    let engine = an_engine(&row()).insert(conn).await?.id;
    let kind = row();
    source_kind::ActiveModel {
        id: Set(kind.id),
        workspace_id: Set(kind.workspace),
        domain_pattern: Set(format!("*.reviews-{}.example.com", project.simple())),
        kind: Set("review".to_owned()),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await?;
    Ok(Setup {
        project,
        company,
        prompt,
        engine,
    })
}

#[tokio::test]
async fn no_workspace_sees_the_rows_of_another() {
    let database = database().await;
    let fill = async |txn: &TenantTxn| {
        let setup = add_setup(txn).await?;
        add_answers(txn, &setup).await.map(drop)
    };
    Probe::start(&database, fill).await.expect("no leak");
}

#[tokio::test]
async fn the_database_refuses_a_brand_that_is_none() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let project = SystemIds.next();
    let with = |change: fn(&mut brand::ActiveModel)| {
        let mut row = a_brand(&Row::of(&txn, project));
        change(&mut row);
        row
    };
    let cases = [
        (with(|_| {}), None),
        (with(|row| row.name = Set(String::new())), Some("name")),
        (
            with(|row| row.host = Set("https://acme.example.com".to_owned())),
            Some("host"),
        ),
        (
            with(|row| row.host = Set("Acme.example.com".to_owned())),
            Some("host"),
        ),
        (
            with(|row| row.scope_path = Set(Some("salons".to_owned()))),
            Some("scope_path"),
        ),
        (
            with(|row| row.retention_months = Set(0)),
            Some("retention_months"),
        ),
        (
            with(|row| row.retention_months = Set(121)),
            Some("retention_months"),
        ),
        (with(|row| row.revision = Set(-1)), Some("revision")),
        (
            with(|row| row.judge_plugin_id = Set(Some(String::new()))),
            Some("judge_plugin_id"),
        ),
        (
            with(|row| row.judge_model = Set(Some("m".repeat(201)))),
            Some("judge_model"),
        ),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("visibility_brands_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

#[tokio::test]
async fn the_database_refuses_a_prompt_that_is_none() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let project = SystemIds.next();
    let with = |change: fn(&mut prompt::ActiveModel)| {
        let mut row = a_prompt(&Row::of(&txn, project));
        change(&mut row);
        row
    };
    let cases = [
        (with(|_| {}), None),
        (with(|row| row.text = Set("a".repeat(1000))), None),
        (with(|row| row.text = Set("a".repeat(1001))), Some("text")),
        (with(|row| row.text = Set(String::new())), Some("text")),
        (
            with(|row| row.country = Set("us".to_owned())),
            Some("country"),
        ),
        (
            with(|row| row.language = Set("English".to_owned())),
            Some("language"),
        ),
        (
            with(|row| row.pool_position = Set(Some(-1))),
            Some("pool_position"),
        ),
        (
            with(|row| row.intent = Set(Some(String::new()))),
            Some("intent"),
        ),
        (
            with(|row| row.intent = Set(Some("buy".to_owned()))),
            Some("intent_kind"),
        ),
        (
            with(|row| row.stage = Set(Some("late".to_owned()))),
            Some("stage_kind"),
        ),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("visibility_prompts_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

#[tokio::test]
async fn the_database_refuses_an_engine_asked_too_often() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let project = SystemIds.next();
    for (samples, rule) in [
        (1, None),
        (96, None),
        (0, Some("samples_per_day")),
        (97, Some("samples_per_day")),
    ] {
        let mut row = an_engine(&Row::of(&txn, project));
        row.engine_key = Set(format!("route-{samples}"));
        row.samples_per_day = Set(samples);
        let rule = rule.map(|one| format!("visibility_engines_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{samples}");
    }
}

#[tokio::test]
async fn what_belongs_to_a_company_or_a_prompt_goes_with_it() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let setup = add_setup(&txn).await.expect("a project");
    let conn = txn.conn();
    company::Entity::delete_by_id(setup.company)
        .exec(conn)
        .await
        .expect("gone");
    prompt::Entity::delete_by_id(setup.prompt)
        .exec(conn)
        .await
        .expect("gone");
    let left = [
        company_name::Entity::find().count(conn).await,
        company_domain::Entity::find().count(conn).await,
        prompt_tag::Entity::find().count(conn).await,
    ];
    for count in left {
        assert_eq!(count.expect("a number"), 0);
    }
    let engines = engine::Entity::find_by_id(setup.engine).count(conn).await;
    assert_eq!(engines.expect("a number"), 1, "an engine stays");
}

#[tokio::test]
async fn a_prompt_is_asked_once_per_country() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let project = SystemIds.next();
    a_prompt(&Row::of(&txn, project))
        .insert(txn.conn())
        .await
        .expect("the first");
    let again = broken_rule(&txn, a_prompt(&Row::of(&txn, project))).await;
    assert_eq!(again.as_deref(), Some("visibility_prompts_once"));
    let mut elsewhere = a_prompt(&Row::of(&txn, project));
    elsewhere.country = Set("GB".to_owned());
    assert_eq!(broken_rule(&txn, elsewhere).await, None);
}
