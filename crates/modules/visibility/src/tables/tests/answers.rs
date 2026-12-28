// SPDX-License-Identifier: Apache-2.0
//! The rows of the second part: samples, answers and what came with them, verdicts, day counts and the work around them.

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_db::testing::{TestDatabase, broken_rule};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::Module as _;
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use sea_orm::{DatabaseBackend, FromQueryResult, Statement};
use sea_orm_migration::{MigrationTrait as _, SchemaManager};
use serde_json::json;
use time::macros::date;

use super::{Row, Setup, add_setup, database, first_workspace};
use crate::VisibilityModule;
use crate::migrations::{CreateDayReads, CreateStaleDays};
use crate::store::weeks::Weeks;
use crate::tables::answers::{answer, answer_extra, answer_search, citation, page, slot};
use crate::tables::days::{
    day_company, day_domain, day_pair, day_read, day_search, setting_day, stale_day,
};
use crate::tables::judged::{claim, fact, name_seen, verdict};
use crate::tables::kinds::{
    AnswerFormat, AnswerSource, CallKind, CallOutcome, ClaimVerdict, ExtraKind, ItemState,
    MentionState, Mode, NoticeKind, ReadState, ReportState, SearchesState, SettingKind, SetupState,
    SkipReason, SlotState, Tone,
};
use crate::tables::setup::{notice, pause, retention};
use crate::tables::work::{
    comment, deletion, import, model_call, opportunity, opportunity_item, rebuild, report,
    setup_run,
};

/// What every row of the second part carries beside its own columns.
macro_rules! common {
    ($row:expr) => {
        (
            Set($row.id),
            Set($row.workspace),
            Set($row.project),
            Set(TEST_NOW),
            Set(TEST_NOW),
        )
    };
}

fn a_slot(row: &Row, setup: &Setup) -> slot::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    slot::ActiveModel {
        id,
        workspace_id,
        project_id,
        prompt_id: Set(setup.prompt),
        engine_id: Set(setup.engine),
        country: Set("US".to_owned()),
        language: Set("en".to_owned()),
        due_at: Set(TEST_NOW),
        state: Set(SlotState::Answered),
        reason: Set(None),
        attempt: Set(1),
        mode: Set(Mode::Fast),
        answer_id: Set(None),
        price_estimate: Set(Some(10_000)),
        run_now: Set(false),
        ticket: Set(None),
        created_at,
        updated_at,
    }
}

fn an_answer(row: &Row, setup: &Setup, source_ref: &str) -> answer::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    answer::ActiveModel {
        id,
        workspace_id,
        project_id,
        slot_id: Set(None),
        prompt_id: Set(setup.prompt),
        engine_id: Set(setup.engine),
        plugin_id: Set("ever.answer.fake".to_owned()),
        model_version: Set(Some("fake-2026-01".to_owned())),
        country: Set("US".to_owned()),
        language: Set("en".to_owned()),
        asked_at: Set(TEST_NOW),
        received_at: Set(TEST_NOW),
        text: Set("Birch Schedule is the choice of most salons.".to_owned()),
        format: Set(AnswerFormat::Markdown),
        refused: Set(Some(false)),
        searches_state: Set(SearchesState::Shown),
        source: Set(AnswerSource::Imported),
        source_ref: Set(source_ref.to_owned()),
        derived_version: Set(1),
        reported_cost: Set(Some(9_500)),
        created_at,
        updated_at,
    }
}

fn a_verdict(row: &Row, answer: Uuid, company: Uuid) -> verdict::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    verdict::ActiveModel {
        id,
        workspace_id,
        project_id,
        answer_id: Set(answer),
        company_id: Set(company),
        state: Set(MentionState::Named),
        recommended: Set(true),
        tone: Set(Some(Tone::Positive)),
        mention_confidence: Set(Some(0.9)),
        tone_confidence: Set(Some(0.8)),
        passage_start: Set(Some(0)),
        passage_end: Set(Some(44)),
        first_offset: Set(Some(0)),
        mention_count: Set(1),
        position: Set(Some(1)),
        judge_version: Set("fake-cues-1".to_owned()),
        subject_key: Set(Some("choice of salons".to_owned())),
        created_at,
        updated_at,
    }
}

fn a_day_pair(row: &Row, setup: &Setup) -> day_pair::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    day_pair::ActiveModel {
        id,
        workspace_id,
        project_id,
        day: Set(TEST_NOW.date()),
        prompt_id: Set(setup.prompt),
        engine_id: Set(setup.engine),
        country: Set("US".to_owned()),
        planned: Set(3),
        answered: Set(2),
        refused: Set(1),
        empty: Set(0),
        not_checked: Set(1),
        read: Set(1),
        created_at,
        updated_at,
    }
}

fn a_report(row: &Row) -> report::ActiveModel {
    let (id, workspace_id, _, created_at, updated_at) = common!(row);
    report::ActiveModel {
        id,
        workspace_id,
        project_id: Set(None),
        brand_name: Set("Cedar Salon Suite".to_owned()),
        website: Set("cedar.example.com".to_owned()),
        state: Set(ReportState::Done),
        phase: Set(Some("figures".to_owned())),
        progress: Set(100),
        share_key_hash: Set(Some(format!("{:064x}", row.id.as_u128()))),
        result: Set(Some(json!({ "share_of_voice": 0.4 }))),
        price: Set(Some(120_000)),
        created_at,
        updated_at,
    }
}

pub(crate) fn a_model_call(row: &Row) -> model_call::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    model_call::ActiveModel {
        id,
        workspace_id,
        project_id,
        kind: Set(CallKind::Judge),
        day: Set(TEST_NOW.date()),
        plugin_id: Set("ever.model.fake".to_owned()),
        answered_by: Set(Some("fake-model".to_owned())),
        input_tokens: Set(Some(1_200)),
        output_tokens: Set(Some(300)),
        price_micros: Set(Some(450)),
        outcome: Set(CallOutcome::Answered),
        created_at,
        updated_at,
    }
}

fn a_setup_run(row: &Row, call: Option<Uuid>) -> setup_run::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    setup_run::ActiveModel {
        id,
        workspace_id,
        project_id,
        state: Set(SetupState::Done),
        plugin_id: Set("ever.model.fake".to_owned()),
        chosen_model: Set(None),
        message: Set(None),
        draft: Set(Some(json!({ "brand": { "name": "Acme Booking" } }))),
        call_id: Set(call),
        created_at,
        updated_at,
    }
}

fn an_import(row: &Row) -> import::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    import::ActiveModel {
        id,
        workspace_id,
        project_id,
        plugin_id: Set("ever.history.file".to_owned()),
        source_project: Set("salon-project".to_owned()),
        cursor: Set(Some("line-6".to_owned())),
        imported: Set(6),
        read_at: Set(Some(TEST_NOW)),
        failure: Set(None),
        failed_at: Set(None),
        created_at,
        updated_at,
    }
}

fn a_retention(row: &Row) -> retention::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    retention::ActiveModel {
        id,
        workspace_id,
        project_id,
        chosen: Set(true),
        months: Set(Some(24)),
        removed_through: Set(None),
        gone_through: Set(None),
        leaving_through: Set(None),
        leaves_on: Set(None),
        removed_answers: Set(0),
        created_at,
        updated_at,
    }
}

fn a_notice(row: &Row) -> notice::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    notice::ActiveModel {
        id,
        workspace_id,
        project_id,
        kind: Set(NoticeKind::Gap),
        subject_id: Set(SystemIds.next()),
        created_at,
        updated_at,
    }
}

fn a_setting_day(row: &Row) -> setting_day::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    setting_day::ActiveModel {
        id,
        workspace_id,
        project_id,
        day: Set(TEST_NOW.date()),
        kind: Set(SettingKind::Names),
        created_at,
        updated_at,
    }
}

fn a_stale_day(row: &Row) -> stale_day::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    stale_day::ActiveModel {
        id,
        workspace_id,
        project_id,
        day: Set(TEST_NOW.date()),
        mark: Set(row.id),
        created_at,
        updated_at,
    }
}

fn a_deletion(row: &Row) -> deletion::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    deletion::ActiveModel {
        id,
        workspace_id,
        project_id,
        ended_at: Set(Some(TEST_NOW)),
        prompts: Set(12),
        answers: Set(340),
        month: Set(date!(2026 - 03 - 01)),
        spent_micros: Set(0),
        day: Set(TEST_NOW.date()),
        asked: Set(0),
        created_at,
        updated_at,
    }
}

fn a_name_seen(row: &Row) -> name_seen::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    name_seen::ActiveModel {
        id,
        workspace_id,
        project_id,
        name_key: Set("birch booking".to_owned()),
        first_day: Set(TEST_NOW.date()),
        created_at,
        updated_at,
    }
}

fn a_pause(row: &Row) -> pause::ActiveModel {
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row);
    pause::ActiveModel {
        id,
        workspace_id,
        project_id,
        paused_at: Set(TEST_NOW),
        created_at,
        updated_at,
    }
}

/// One more stored answer that names each of the companies.
pub(crate) async fn add_judged_answer(
    txn: &TenantTxn,
    setup: &Setup,
    companies: &[Uuid],
) -> Result<Uuid, DbErr> {
    let conn = txn.conn();
    let row = || Row::of(txn, setup.project);
    let first = row();
    let reference = first.id.to_string();
    let answer = an_answer(&first, setup, &reference).insert(conn).await?.id;
    for &company in companies {
        a_verdict(&row(), answer, company).insert(conn).await?;
    }
    Ok(answer)
}

/// One row in every table of the second part, for a project set up by [`add_setup`].
#[expect(clippy::too_many_lines, reason = "one row per table, each written out")]
pub(crate) async fn add_answers(txn: &TenantTxn, setup: &Setup) -> Result<(), DbErr> {
    let conn = txn.conn();
    let row = || Row::of(txn, setup.project);
    let slot = a_slot(&row(), setup).insert(conn).await?.id;
    let mut kept = an_answer(&row(), setup, &slot.to_string());
    kept.slot_id = Set(Some(slot));
    kept.source = Set(AnswerSource::Sampled);
    let answer = kept.insert(conn).await?.id;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let search = answer_search::ActiveModel {
        id,
        workspace_id,
        project_id,
        answer_id: Set(answer),
        position: Set(0),
        query: Set("salon booking app reviews".to_owned()),
        query_key: Set("salon booking app reviews".to_owned()),
        created_at,
        updated_at,
    };
    search.insert(conn).await?;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let extra = answer_extra::ActiveModel {
        id,
        workspace_id,
        project_id,
        answer_id: Set(answer),
        kind: Set(ExtraKind::Sponsored),
        position: Set(0),
        title: Set("Cedar Salon Suite".to_owned()),
        url: Set(Some("https://cedar.example.com/offer".to_owned())),
        company_id: Set(Some(setup.company)),
        price: Set(Some("29 US dollars".to_owned())),
        created_at,
        updated_at,
    };
    extra.insert(conn).await?;
    let page_key = "reviews.example.com/salon-apps".to_owned();
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let cited = citation::ActiveModel {
        id,
        workspace_id,
        project_id,
        answer_id: Set(answer),
        position: Set(0),
        url_as_returned: Set("https://reviews.example.com/salon-apps?utm_source=chat".to_owned()),
        url: Set("https://reviews.example.com/salon-apps".to_owned()),
        page_key: Set(page_key.clone()),
        domain: Set("reviews.example.com".to_owned()),
        title: Set(Some("The best salon apps".to_owned())),
        kind: Set(Some("review".to_owned())),
        page_type: Set(Some("list".to_owned())),
        created_at,
        updated_at,
    };
    cited.insert(conn).await?;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let read = page::ActiveModel {
        id,
        workspace_id,
        project_id,
        page_key: Set(page_key.clone()),
        url: Set("https://reviews.example.com/salon-apps".to_owned()),
        kind: Set(Some("review".to_owned())),
        page_type: Set(Some("list".to_owned())),
        read_at: Set(Some(TEST_NOW)),
        read_state: Set(ReadState::Read),
        text: Set(Some("Birch Schedule leads the list.".to_owned())),
        published_at: Set(Some(TEST_NOW)),
        author: Set(Some("A. Writer".to_owned())),
        created_at,
        updated_at,
    };
    read.insert(conn).await?;
    a_verdict(&row(), answer, setup.company)
        .insert(conn)
        .await?;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let stated = fact::ActiveModel {
        id,
        workspace_id,
        project_id,
        statement: Set("Acme Booking costs 19 US dollars a month.".to_owned()),
        kind: Set("price".to_owned()),
        value: Set(Some("19".to_owned())),
        source_url: Set(Some("https://acme.example.com/pricing".to_owned())),
        created_at,
        updated_at,
    };
    let fact = stated.insert(conn).await?.id;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let held = claim::ActiveModel {
        id,
        workspace_id,
        project_id,
        answer_id: Set(answer),
        company_id: Set(setup.company),
        fact_id: Set(Some(fact)),
        passage_start: Set(0),
        passage_end: Set(44),
        verdict: Set(ClaimVerdict::Contradicts),
        page_key: Set(Some(page_key.clone())),
        created_at,
        updated_at,
    };
    held.insert(conn).await?;
    a_day_pair(&row(), setup).insert(conn).await?;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let named = day_company::ActiveModel {
        id,
        workspace_id,
        project_id,
        day: Set(TEST_NOW.date()),
        prompt_id: Set(setup.prompt),
        engine_id: Set(setup.engine),
        country: Set("US".to_owned()),
        company_id: Set(setup.company),
        named: Set(2),
        recommended: Set(1),
        knows_nothing: Set(0),
        placed: Set(1),
        position_squares: Set(1),
        position_sum: Set(3),
        first_places: Set(1),
        positive: Set(1),
        neutral: Set(1),
        mixed: Set(0),
        negative: Set(0),
        created_at,
        updated_at,
    };
    named.insert(conn).await?;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let read = day_read::ActiveModel {
        id,
        workspace_id,
        project_id,
        day: Set(TEST_NOW.date()),
        prompt_id: Set(setup.prompt),
        engine_id: Set(setup.engine),
        country: Set("US".to_owned()),
        answers: Set(2),
        companies: Set(vec![setup.company]),
        created_at,
        updated_at,
    };
    read.insert(conn).await?;
    let weeks = Weeks::of(txn, setup.project, TEST_NOW.date(), TEST_NOW);
    weeks.add_up().await?;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let domain = day_domain::ActiveModel {
        id,
        workspace_id,
        project_id,
        day: Set(TEST_NOW.date()),
        prompt_id: Set(setup.prompt),
        engine_id: Set(setup.engine),
        country: Set("US".to_owned()),
        domain: Set("reviews.example.com".to_owned()),
        kind: Set(Some("review".to_owned())),
        citations: Set(2),
        answers: Set(2),
        place_sum: Set(2),
        answers_naming_brand: Set(1),
        created_at,
        updated_at,
    };
    domain.insert(conn).await?;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let searched = day_search::ActiveModel {
        id,
        workspace_id,
        project_id,
        day: Set(TEST_NOW.date()),
        prompt_id: Set(setup.prompt),
        engine_id: Set(setup.engine),
        country: Set("US".to_owned()),
        query_key: Set("salon booking app reviews".to_owned()),
        answers: Set(1),
        answers_read: Set(1),
        answers_naming_brand: Set(0),
        created_at,
        updated_at,
    };
    searched.insert(conn).await?;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let again = rebuild::ActiveModel {
        id,
        workspace_id,
        project_id,
        answer_id: Set(answer),
        reason: Set("company_changed".to_owned()),
        priority: Set(0),
        stamp: Set(1),
        created_at,
        updated_at,
    };
    again.insert(conn).await?;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let digest = opportunity::ActiveModel {
        id,
        workspace_id,
        project_id,
        made_at: Set(TEST_NOW),
        language: Set("en".to_owned()),
        model: Set(Some("fake-model".to_owned())),
        summary: Set("Reviews of salon apps name Birch, not Acme.".to_owned()),
        risks: Set(None),
        price: Set(Some(2_000)),
        created_at,
        updated_at,
    };
    let opportunity = digest.insert(conn).await?.id;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let item = opportunity_item::ActiveModel {
        id,
        workspace_id,
        project_id,
        opportunity_id: Set(opportunity),
        kind: Set("content_gap".to_owned()),
        title: Set("Ask the review site to list Acme".to_owned()),
        body: Set("The page cited most names two competitors and not Acme.".to_owned()),
        prompt_ids: Set(vec![setup.prompt]),
        page_keys: Set(vec![page_key]),
        action_id: Set(None),
        state: Set(ItemState::Open),
        created_at,
        updated_at,
    };
    item.insert(conn).await?;
    let (id, workspace_id, project_id, created_at, updated_at) = common!(row());
    let note = comment::ActiveModel {
        id,
        workspace_id,
        project_id,
        subject_kind: Set("answer".to_owned()),
        subject_id: Set(answer.to_string()),
        author_id: Set(SystemIds.next()),
        author_is_key: Set(false),
        body: Set("Worth a correction.".to_owned()),
        assignee_id: Set(None),
        due_on: Set(Some(TEST_NOW.date())),
        done_at: Set(None),
        created_at,
        updated_at,
    };
    note.insert(conn).await?;
    a_report(&row()).insert(conn).await?;
    let call = a_model_call(&row()).insert(conn).await?.id;
    a_setup_run(&row(), Some(call)).insert(conn).await?;
    an_import(&row()).insert(conn).await?;
    a_name_seen(&row()).insert(conn).await?;
    a_pause(&row()).insert(conn).await?;
    a_deletion(&row()).insert(conn).await?;
    a_stale_day(&row()).insert(conn).await?;
    a_retention(&row()).insert(conn).await?;
    a_notice(&row()).insert(conn).await?;
    a_setting_day(&row()).insert(conn).await?;
    Ok(())
}

#[tokio::test]
async fn two_inserts_of_one_source_answer_keep_one_row() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let setup = add_setup(&txn).await.expect("a project");
    let once = OnConflict::columns([
        answer::Column::WorkspaceId,
        answer::Column::ProjectId,
        answer::Column::Source,
        answer::Column::SourceRef,
    ])
    .do_nothing()
    .to_owned();
    for _ in 0..2 {
        let row = an_answer(&Row::of(&txn, setup.project), &setup, "run-0001");
        let kept = answer::Entity::insert(row).on_conflict(once.clone());
        kept.exec_without_returning(txn.conn())
            .await
            .expect("kept or passed over");
    }
    let rows = answer::Entity::find()
        .count(txn.conn())
        .await
        .expect("a number");
    assert_eq!(rows, 1);
    let mut sampled = an_answer(&Row::of(&txn, setup.project), &setup, "run-0001");
    sampled.source = Set(AnswerSource::Sampled);
    assert_eq!(
        broken_rule(&txn, sampled).await,
        None,
        "another source keeps its own"
    );
}

#[tokio::test]
async fn a_slot_is_skipped_with_its_reason_and_only_then() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let setup = add_setup(&txn).await.expect("a project");
    let with = |state, reason| {
        let mut row = a_slot(&Row::of(&txn, setup.project), &setup);
        row.state = Set(state);
        row.reason = Set(reason);
        row
    };
    let cases = [
        (with(SlotState::Skipped, Some(SkipReason::Ceiling)), None),
        (with(SlotState::Planned, None), None),
        (with(SlotState::Skipped, None), Some("skipped")),
        (
            with(SlotState::Failed, Some(SkipReason::NoKey)),
            Some("skipped"),
        ),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("visibility_slots_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

#[tokio::test]
async fn a_verdict_keeps_tone_and_choice_for_a_real_mention() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let setup = add_setup(&txn).await.expect("a project");
    let mut kept = an_answer(&Row::of(&txn, setup.project), &setup, "run-0002");
    kept.source = Set(AnswerSource::Imported);
    let answer = kept.insert(txn.conn()).await.expect("an answer").id;
    let with = |change: fn(&mut verdict::ActiveModel)| {
        let mut row = a_verdict(&Row::of(&txn, setup.project), answer, setup.company);
        change(&mut row);
        row
    };
    let cases = [
        (with(|_| {}), None),
        (
            with(|row| row.state = Set(MentionState::KnowsNothing)),
            Some("named"),
        ),
        (
            with(|row| {
                row.state = Set(MentionState::OtherMeaning);
                row.tone = Set(None);
                row.tone_confidence = Set(None);
                row.recommended = Set(false);
            }),
            None,
        ),
        (
            with(|row| row.tone_confidence = Set(None)),
            Some("tone_confidence"),
        ),
        (
            with(|row| row.mention_confidence = Set(Some(1.5))),
            Some("confidence"),
        ),
        (with(|row| row.passage_end = Set(Some(0))), Some("passage")),
        (with(|row| row.passage_end = Set(None)), Some("passage")),
        (with(|row| row.position = Set(Some(0))), Some("position")),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("visibility_verdicts_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

#[tokio::test]
async fn a_day_counts_no_more_than_was_planned() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let setup = add_setup(&txn).await.expect("a project");
    let with = |change: fn(&mut day_pair::ActiveModel)| {
        let mut row = a_day_pair(&Row::of(&txn, setup.project), &setup);
        change(&mut row);
        row
    };
    let cases = [
        (with(|_| {}), None),
        (with(|row| row.not_checked = Set(2)), Some("within_plan")),
        (with(|row| row.refused = Set(3)), Some("refused_answered")),
        (with(|row| row.empty = Set(-1)), Some("empty")),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("visibility_day_pairs_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

#[tokio::test]
async fn the_answers_of_a_prompt_go_with_it_and_its_days_too() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let setup = add_setup(&txn).await.expect("a project");
    add_answers(&txn, &setup).await.expect("the rows");
    let conn = txn.conn();
    let report = report::Entity::find().count(conn).await.expect("a number");
    crate::tables::setup::prompt::Entity::delete_by_id(setup.prompt)
        .exec(conn)
        .await
        .expect("gone");
    let left = [
        slot::Entity::find().count(conn).await,
        answer::Entity::find().count(conn).await,
        citation::Entity::find().count(conn).await,
        verdict::Entity::find().count(conn).await,
        claim::Entity::find().count(conn).await,
        rebuild::Entity::find().count(conn).await,
        day_pair::Entity::find().count(conn).await,
        day_company::Entity::find().count(conn).await,
        day_read::Entity::find().count(conn).await,
    ];
    for count in left {
        assert_eq!(count.expect("a number"), 0);
    }
    let pages = page::Entity::find().count(conn).await.expect("a number");
    assert_eq!((pages, report), (1, 1), "pages and reports stay");
}

#[tokio::test]
async fn a_report_is_done_with_its_result_and_only_then() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let with = |state, result: Option<serde_json::Value>| {
        let mut row = a_report(&Row::of(&txn, SystemIds.next()));
        row.state = Set(state);
        row.result = Set(result);
        row
    };
    let cases = [
        (with(ReportState::Running, None), None),
        (with(ReportState::Done, None), Some("done")),
        (with(ReportState::Failed, Some(json!({}))), Some("done")),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("visibility_reports_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

#[tokio::test]
async fn a_setup_run_keeps_a_draft_when_done_and_words_when_refused() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let with = |state: SetupState, message: Option<&str>, draft: Option<serde_json::Value>| {
        let mut row = a_setup_run(&Row::of(&txn, SystemIds.next()), None);
        row.state = Set(state);
        row.message = Set(message.map(str::to_owned));
        row.draft = Set(draft);
        row
    };
    let words = Some("I cannot help with that.");
    let cases = [
        (with(SetupState::Refused, words, None), None),
        (with(SetupState::Queued, None, None), None),
        (
            with(SetupState::Running, None, Some(json!({}))),
            Some("done"),
        ),
        (with(SetupState::Refused, None, None), Some("said")),
        (with(SetupState::Done, words, Some(json!({}))), Some("said")),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("visibility_setup_runs_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

#[tokio::test]
async fn an_import_names_its_source_counts_up_and_fails_with_a_time() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let with = |change: fn(&mut import::ActiveModel)| {
        let mut row = an_import(&Row::of(&txn, SystemIds.next()));
        change(&mut row);
        row
    };
    let cases = [
        (with(|_| {}), None),
        (
            with(|row| {
                row.failure = Set(Some("source_down".to_owned()));
                row.failed_at = Set(Some(TEST_NOW));
            }),
            None,
        ),
        (
            with(|row| row.source_project = Set(String::new())),
            Some("source_project"),
        ),
        (with(|row| row.imported = Set(-1)), Some("imported")),
        (
            with(|row| row.cursor = Set(Some("c".repeat(2_001)))),
            Some("cursor"),
        ),
        (
            with(|row| row.failure = Set(Some("source_down".to_owned()))),
            Some("failed"),
        ),
        (
            with(|row| row.failed_at = Set(Some(TEST_NOW))),
            Some("failed"),
        ),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("visibility_imports_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

/// A job as its row stands in the table of the host.
#[derive(Debug, PartialEq, Eq, FromQueryResult)]
struct Queued {
    kind: String,
    workspace_id: Uuid,
    record: Uuid,
}

#[tokio::test]
async fn the_migration_that_marks_the_days_queues_one_count_for_each_project() {
    let sets = VisibilityModule.migrations().into_iter();
    let database = TestDatabase::migrated(sets.chain([ever_pinler_jobs::migration_set()])).await;
    let txn = first_workspace(&database).await;
    let workspace = txn.scope().workspace().uuid();
    let mut expected = Vec::new();
    for with_answers in [true, true, false] {
        let setup = add_setup(&txn).await.expect("a set-up");
        if with_answers {
            add_answers(&txn, &setup).await.expect("answers");
            let mut before = an_answer(&Row::of(&txn, setup.project), &setup, "from-a-year-ago");
            before.asked_at = Set(TEST_NOW - time::Duration::days(365));
            before.insert(txn.conn()).await.expect("an older answer");
            expected.push(Queued {
                kind: "count-days".to_owned(),
                workspace_id: workspace,
                record: setup.project,
            });
        }
    }
    txn.commit().await.expect("committed");

    let owner = database.owner().await.txn().await.expect("a transaction");
    let before = "DROP TABLE visibility_stale_days; \
         ALTER TABLE visibility_day_companies DROP COLUMN placed, DROP COLUMN position_squares";
    let undone = owner.conn().execute_unprepared(before).await;
    undone.expect("the tables of the version before");
    let up = CreateStaleDays.up(&SchemaManager::new(owner.conn())).await;
    up.expect("the migration");
    let jobs = "SELECT kind, workspace_id, record FROM host_jobs";
    let jobs = Statement::from_string(DatabaseBackend::Postgres, jobs);
    let queued = Queued::find_by_statement(jobs).all(owner.conn()).await;
    let mut queued = queued.expect("the jobs");
    queued.sort_by_key(|one| one.record);
    expected.sort_by_key(|one| one.record);
    assert_eq!(queued, expected);

    // The counts of before stay in the figures until their days are counted again: read for every company there is.
    let conn = owner.conn();
    let before = "DROP TABLE visibility_day_reads, visibility_week_pairs, visibility_week_reads, visibility_week_companies; \
         ALTER TABLE visibility_day_pairs DROP COLUMN read; \
         DELETE FROM host_jobs; DELETE FROM visibility_stale_days";
    let undone = conn.execute_unprepared(before).await;
    undone.expect("the tables of the version before");
    let up = CreateDayReads.up(&SchemaManager::new(conn)).await;
    up.expect("the next migration");
    let pairs = day_pair::Entity::find().all(conn).await.expect("the pairs");
    assert!(pairs.iter().all(|one| one.read == one.answered));
    let mut answered: Vec<(Uuid, i32)> = pairs
        .iter()
        .map(|one| (one.project_id, one.answered))
        .collect();
    let reads = day_read::Entity::find().all(conn).await.expect("the reads");
    let mut read: Vec<(Uuid, i32)> = reads
        .iter()
        .map(|one| (one.project_id, one.answers))
        .collect();
    answered.sort_unstable();
    read.sort_unstable();
    assert_eq!(read, answered);
    let marked = stale_day::Entity::find().count(conn).await;
    assert_eq!(marked.expect("the days"), 4, "each day is counted again");
}
