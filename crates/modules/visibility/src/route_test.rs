// SPDX-License-Identifier: Apache-2.0
//! The daily test question: once a day, when the operator set one, every route of an answer engine built with the
//! operator's account is asked it once, so the route status can tell a route that works from one that fails even where
//! no workspace asked anything. The operator pays for it: it adds no slot and no answer, no workspace is charged, and no
//! ceiling counts it.

use std::time::Duration as Every;

use async_trait::async_trait;
use ever_pinler_answer_engine_api::{AnswerEngine, Asked, Market, Mode, Question};
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::name::TaskName;
use ever_pinler_db::DbErr;
use ever_pinler_jobs::{IntervalTask, JobError, TaskHandler};
use ever_pinler_module_api::{Contributions, ModuleContext};
use sea_orm::ActiveValue::Set;
use sea_orm::QueryOrder;
use sea_orm::entity::prelude::*;
use time::{Duration, OffsetDateTime};

use crate::domain::sampled::{Outcome, kept};
use crate::tables::work::route_test;

/// The variable that holds the question. Empty or unset: off.
pub(crate) const PROMPT: &str = "PINLER_VISIBILITY_DAILY_TEST_PROMPT";
/// A route asked within this long is not asked again, so a turn that runs twice pays once.
const ASKED_LATELY: Duration = Duration::hours(20);
/// How long until the next turn when nothing could be asked: the usual time, because only the operator can change it.
const NEXT_TURN: Every = Every::from_hours(24);
/// Where the question is asked from.
const COUNTRY: &str = "US";
const LANGUAGE: &str = "en";

/// The task that asks it.
pub(crate) fn task() -> IntervalTask<ModuleContext> {
    let name = TaskName::from_static("daily-test");
    IntervalTask::new(name, NEXT_TURN, DailyTest).limit(Every::from_mins(30))
}

struct DailyTest;

#[async_trait]
impl TaskHandler<ModuleContext> for DailyTest {
    async fn run(&self, cx: &ModuleContext) -> Result<(), JobError> {
        let prompt = cx.env().get(PROMPT).unwrap_or_default().trim().to_owned();
        if prompt.is_empty() {
            return Ok(());
        }
        let engines = cx.operator_connections::<dyn AnswerEngine>().await?;
        for one in &engines.working {
            let plugin = one.part.to_string();
            ask_every_route(cx, &plugin, one.contract.as_ref(), &prompt).await?;
        }
        asked_nowhere(&engines).map_or(Ok(()), |why| Err(JobError::not_now(why, NEXT_TURN)))
    }
}

/// Why the question was not asked of an engine the operator counts on: no engine has an account of the operator, or some
/// could not be built. The turn ends with it, so it stands beside the task where the operator looks.
fn asked_nowhere(engines: &Contributions<dyn AnswerEngine>) -> Option<String> {
    if !engines.broken.is_empty() {
        let broken = engines.broken.iter();
        let broken: Vec<String> = broken
            .map(|one| format!("{}: {}", one.part, one.why))
            .collect();
        return Some(format!("not asked of {}", broken.join(", ")));
    }
    engines.working.is_empty().then(|| {
        format!("{PROMPT} is set and no answer engine has an account of the operator, so nothing was asked")
    })
}

/// Asks the question once on each route of one plugin that was not asked lately.
async fn ask_every_route(
    cx: &ModuleContext,
    plugin: &str,
    engine: &dyn AnswerEngine,
    prompt: &str,
) -> Result<(), DbErr> {
    let call = cx.installation_call();
    let routes = match engine.routes(&call, Nothing {}).await {
        Ok(routes) => routes,
        Err(error) => {
            tracing::warn!(plugin, code = %error.code, "the routes of a plugin were not read");
            return Ok(());
        }
    };
    for route in routes.routes {
        if asked_lately(cx, plugin, &route.id).await? {
            continue;
        }
        let question = Question {
            engine: route.id.clone(),
            prompt: prompt.to_owned(),
            market: Market::new(COUNTRY, LANGUAGE),
            mode: Mode::Fast,
        };
        let asked_at = cx.now();
        let asked = engine.ask(&cx.installation_call(), question).await;
        let seconds = (cx.now() - asked_at).whole_seconds();
        let mut row = route_test::ActiveModel {
            id: Set(cx.ids().next()),
            plugin_id: Set(plugin.to_owned()),
            route: Set(route.id.clone()),
            asked_at: Set(asked_at),
            seconds: Set(None),
            code: Set(None),
            reported_micros: Set(None),
            created_at: Set(cx.now()),
            updated_at: Set(cx.now()),
            ..Default::default()
        };
        match asked {
            Ok(Asked::Answered { answer }) => {
                row.outcome = Set(outcome_name(kept(&answer).outcome).to_owned());
                row.seconds = Set(i32::try_from(seconds).ok());
                let reported = answer
                    .reported_cost_micros
                    .and_then(|micros| i64::try_from(micros).ok());
                row.reported_micros = Set(reported);
            }
            Ok(Asked::Queued { .. }) => row.outcome = Set("queued".to_owned()),
            Err(error) => {
                row.outcome = Set("failed".to_owned());
                row.code = Set(Some(error.code.into_owned()));
            }
        }
        keep(cx, row).await?;
    }
    Ok(())
}

const fn outcome_name(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Answered => "answered",
        Outcome::Refused => "refused",
        Outcome::Empty => "empty",
    }
}

async fn asked_lately(cx: &ModuleContext, plugin: &str, route: &str) -> Result<bool, DbErr> {
    let txn = cx.db().plain_txn().await?;
    let found = route_test::Entity::find()
        .filter(route_test::Column::PluginId.eq(plugin))
        .filter(route_test::Column::Route.eq(route))
        .filter(route_test::Column::AskedAt.gt(cx.now() - ASKED_LATELY))
        .count(txn.conn())
        .await?;
    txn.commit().await?;
    Ok(found > 0)
}

async fn keep(cx: &ModuleContext, row: route_test::ActiveModel) -> Result<(), DbErr> {
    let txn = cx.db().plain_txn().await?;
    row.insert(txn.conn()).await?;
    txn.commit().await
}

/// The last test of each route asked since this time, by plugin and route.
pub(crate) async fn latest_since(
    cx: &ModuleContext,
    since: OffsetDateTime,
) -> Result<Vec<route_test::Model>, DbErr> {
    let txn = cx.db().plain_txn().await?;
    let rows = route_test::Entity::find()
        .filter(route_test::Column::AskedAt.gt(since))
        .order_by_desc(route_test::Column::AskedAt)
        .all(txn.conn())
        .await?;
    txn.commit().await?;
    let mut latest: Vec<route_test::Model> = Vec::new();
    for row in rows {
        let seen = latest
            .iter()
            .any(|one| one.plugin_id == row.plugin_id && one.route == row.route);
        if !seen {
            latest.push(row);
        }
    }
    Ok(latest)
}
