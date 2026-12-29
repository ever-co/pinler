// SPDX-License-Identifier: Apache-2.0
//! Buyer questions on answer routes: which saved checks ask them and on which schedules, pausing those, and asking
//! every question of a list on one route, as the old app did it.

use ever_pinler_core::contract::CallError;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::Project;
use ever_pinler_research_api::{
    ANSWERS, QUESTION_CONTEXT, QuestionRoutes, Route, ScheduleId, TrackAction, TrackAsked,
    TrackOutcome, TrackStep, Tracked, WatchId, question_of,
};
use ever_pinler_stable_json::canonical;
use sea_orm::sea_query::extension::postgres::PgExpr as _;
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::due::turn;
use crate::schedules::{self, NewSchedule};
use crate::service::Done;
use crate::tables::{schedule, watch};
use crate::watches::{self, NewWatch};

/// The kind of a check that asks a buyer question.
const PROMPT: &str = "prompt";
/// The longest name of a check, in characters.
const LONGEST_NAME: usize = 160;

/// Which checks of a project to look at.
pub(super) enum Which<'a> {
    /// Those that ask these questions.
    Asking(&'a [String]),
    /// Those of a supplier.
    Of(&'a str),
}

/// A check that asks a question, with the schedules that ask exactly what it asks, the oldest first.
pub(super) struct Routed {
    watch: watch::Model,
    planned: Vec<schedule::Model>,
}

/// The checks that ask buyer questions on answer routes, the oldest first.
pub(super) async fn routed(
    txn: &TenantTxn,
    project: Uuid,
    which: Which<'_>,
) -> Result<Vec<Routed>, DbErr> {
    use {schedule::Column as S, watch::Column as W};
    let asking = watch::Entity::find()
        .filter(W::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(W::ProjectId.eq(project))
        .filter(W::Kind.eq(PROMPT))
        .filter(W::Capability.eq(ANSWERS));
    let asking = match which {
        Which::Asking(questions) => {
            let question = Expr::col(W::Input).cast_json_field("prompt");
            asking.filter(question.is_in(questions))
        }
        Which::Of(provider) => asking.filter(W::ProviderId.eq(provider)),
    };
    let asking = asking.order_by_asc(W::CreatedAt).order_by_asc(W::Id);
    let watches = asking.all(txn.conn()).await?;
    if watches.is_empty() {
        return Ok(Vec::new());
    }
    let planned = schedule::Entity::find()
        .filter(S::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(S::ProjectId.eq(project))
        .filter(S::Capability.eq(ANSWERS))
        .order_by_asc(S::CreatedAt)
        .order_by_asc(S::Id)
        .all(txn.conn())
        .await?;
    let planned: Vec<(String, schedule::Model)> = planned
        .into_iter()
        .map(|row| (canonical(&row.input), row))
        .collect();
    let routed = watches.into_iter().map(|watch| {
        let asks = canonical(&watch.input);
        let same = planned
            .iter()
            .filter(|(input, row)| row.provider_id == watch.provider_id && *input == asks);
        let planned = same.map(|(_, row)| row.clone()).collect();
        Routed { watch, planned }
    });
    Ok(routed.collect())
}

fn stated<'a>(watch: &'a watch::Model, name: &str) -> Option<&'a str> {
    watch.input.get(name).and_then(Value::as_str)
}

fn route_of(Routed { watch, planned }: &Routed) -> Route {
    let first = planned.first();
    Route {
        watch: WatchId(watch.id),
        provider: watch.provider_id.clone(),
        engine: stated(watch, "engine").map(str::to_owned),
        model: stated(watch, "model").map(str::to_owned),
        schedule: first.map(|row| ScheduleId(row.id)),
        interval_minutes: first.and_then(|row| u32::try_from(row.interval_minutes).ok()),
        enabled: first.map(|row| row.enabled),
        next_run_at: first.map(|row| row.next_run_at),
    }
}

/// Each question once, in the order asked, with the checks that ask it.
pub(super) fn routes_of(questions: Vec<String>, found: &[Routed]) -> Vec<QuestionRoutes> {
    let mut answered: Vec<QuestionRoutes> = Vec::with_capacity(questions.len());
    for question in questions {
        if answered.iter().any(|one| one.question == question) {
            continue;
        }
        let asking = found
            .iter()
            .filter(|one| stated(&one.watch, "prompt") == Some(question.as_str()));
        let routes = asking.map(route_of).collect();
        answered.push(QuestionRoutes { question, routes });
    }
    answered
}

/// Pauses the running schedules of some checks and says how many. They keep their next time, so a person can resume
/// them.
pub(super) async fn pause(txn: &TenantTxn, project: Uuid, routed: &[Routed]) -> Result<u64, DbErr> {
    use schedule::Column as S;
    let planned = routed.iter().flat_map(|one| &one.planned);
    let running: Vec<Uuid> = planned
        .filter(|row| row.enabled)
        .map(|row| row.id)
        .collect();
    if running.is_empty() {
        return Ok(0);
    }
    let paused = schedule::Entity::update_many()
        .col_expr(S::Enabled, Expr::value(false))
        .filter(S::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(S::ProjectId.eq(project))
        .filter(S::Id.is_in(running))
        .filter(S::Enabled.eq(true))
        .exec(txn.conn())
        .await?;
    Ok(paused.rows_affected)
}

/// What a request asks without the fields that follow the product profile and the saved competitors.
fn route_key(input: &Map<String, Value>) -> String {
    let kept = input
        .iter()
        .filter(|(field, _)| !QUESTION_CONTEXT.contains(&field.as_str()));
    let kept: Map<String, Value> = kept
        .map(|(field, value)| (field.clone(), value.clone()))
        .collect();
    canonical(&Value::Object(kept))
}

/// What to do for a request, and the place of the check that asks it already. A check on a schedule comes first, then
/// one with the product name and the competitors of now.
fn step(request: &Map<String, Value>, routed: &[Routed]) -> (TrackAction, Option<usize>) {
    let key = route_key(request);
    let exact = canonical(&Value::Object(request.clone()));
    let asks_it = |one: &&(usize, &Routed)| {
        let input = one.1.watch.input.as_object();
        input.is_some_and(|input| route_key(input) == key)
    };
    let places: Vec<(usize, &Routed)> = routed.iter().enumerate().collect();
    let asking: Vec<&(usize, &Routed)> = places.iter().filter(asks_it).collect();
    let scheduled = || asking.iter().filter(|one| !one.1.planned.is_empty());
    let current = scheduled().find(|one| canonical(&one.1.watch.input) == exact);
    let outdated = scheduled().next();
    match (current, outdated, asking.first()) {
        (Some(current), _, _) => (TrackAction::Keep, Some(current.0)),
        (None, Some(outdated), _) => (TrackAction::Update, Some(outdated.0)),
        (None, None, Some(unscheduled)) => (TrackAction::Schedule, Some(unscheduled.0)),
        (None, None, None) => (TrackAction::Create, None),
    }
}

/// What tracking would do with each request.
pub(super) fn steps(requests: &[Map<String, Value>], routed: &[Routed]) -> Vec<TrackStep> {
    let steps = requests.iter().map(|request| {
        let (action, place) = step(request, routed);
        let found = place.and_then(|place| routed.get(place));
        let planned = found.map_or_default(|one| one.planned.as_slice());
        TrackStep {
            action,
            question: question_of(request).unwrap_or_default().to_owned(),
            watch: found.map(|one| WatchId(one.watch.id)),
            schedules: planned.iter().map(|row| ScheduleId(row.id)).collect(),
        }
    });
    steps.collect()
}

/// The checks of one route in the transaction that changes them.
pub(super) struct Tracking<'a> {
    pub(super) cx: &'a ModuleContext,
    pub(super) txn: &'a TenantTxn,
    pub(super) project: &'a Project,
    pub(super) asked: &'a TrackAsked,
    pub(super) routed: Vec<Routed>,
}

impl Tracking<'_> {
    /// Asks every request on the route: each step sees what the one before it made, so a question named twice is asked
    /// once.
    pub(super) async fn apply(mut self) -> Done<TrackOutcome> {
        let mut outcome = TrackOutcome::default();
        for request in &self.asked.requests {
            let (action, place) = step(request, &self.routed);
            let place = match (action, place) {
                (TrackAction::Keep, _) => continue,
                (TrackAction::Create, _) | (_, None) => self.add_watch(request).await?,
                (TrackAction::Update | TrackAction::Schedule, Some(place)) => {
                    self.renew(place, request).await?;
                    place
                }
            };
            if action != TrackAction::Update {
                self.add_schedule(place, request).await?;
            }
            let tracked = self.tracked(place, request)?;
            if action == TrackAction::Update {
                outcome.updated.push(tracked);
            } else {
                outcome.tracked.push(tracked);
            }
        }
        Ok(outcome)
    }

    fn at(&mut self, place: usize) -> Done<&mut Routed> {
        let lost = || CallError::permanent("lost_step", format!("no check at place {place}"));
        Ok(self.routed.get_mut(place).ok_or_else(lost)?)
    }

    fn tracked(&mut self, place: usize, request: &Map<String, Value>) -> Done<Tracked> {
        let Routed { watch, planned } = self.at(place)?;
        let first = planned.first();
        let unscheduled = || CallError::permanent("lost_step", "a check without a schedule");
        Ok(Tracked {
            question: question_of(request).unwrap_or_default().to_owned(),
            watch: WatchId(watch.id),
            schedule: ScheduleId(first.ok_or_else(unscheduled)?.id),
        })
    }

    async fn add_watch(&mut self, request: &Map<String, Value>) -> Done<usize> {
        let question = question_of(request).unwrap_or_default();
        let new = NewWatch {
            id: self.cx.ids().next(),
            project: self.project.id.0,
            name: question.chars().take(LONGEST_NAME).collect(),
            kind: PROMPT.to_owned(),
            provider: self.asked.provider.clone(),
            capability: ANSWERS.to_owned(),
            input: request.clone(),
            source: None,
            at: self.cx.now(),
        };
        let workspace = self.txn.scope().workspace().0;
        let watch = watches::keep(self.txn, workspace, new).await?;
        let planned = Vec::new();
        self.routed.push(Routed { watch, planned });
        Ok(self.routed.len() - 1)
    }

    /// Gives a check and its schedules the product name and the competitors of now. They keep their timing.
    async fn renew(&mut self, place: usize, request: &Map<String, Value>) -> Done<()> {
        use {schedule::Column as S, watch::Column as W};
        let input = Value::Object(request.clone());
        let txn = self.txn;
        let routed = self.at(place)?;
        let watches = watch::Entity::update_many()
            .col_expr(W::Input, Expr::value(input.clone()))
            .filter(W::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(W::Id.eq(routed.watch.id));
        watches.exec(txn.conn()).await?;
        let ids: Vec<Uuid> = routed.planned.iter().map(|row| row.id).collect();
        let planned = schedule::Entity::update_many()
            .col_expr(S::Input, Expr::value(input.clone()))
            .filter(S::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(S::Id.is_in(ids));
        planned.exec(txn.conn()).await?;
        for row in &mut routed.planned {
            row.input = input.clone();
        }
        routed.watch.input = input;
        Ok(())
    }

    /// Adds a schedule with the first turn of its chain, one interval from now.
    async fn add_schedule(&mut self, place: usize, request: &Map<String, Value>) -> Done<()> {
        let interval = i32::try_from(self.asked.interval_minutes);
        let interval = interval.map_err(|error| {
            CallError::permanent("invalid_tracking", format!("the interval: {error}"))
        })?;
        let project = self.project.id.0;
        let new = NewSchedule {
            id: self.cx.ids().next(),
            project,
            provider: self.asked.provider.clone(),
            capability: ANSWERS.to_owned(),
            input: request.clone(),
            interval_minutes: interval,
            chosen: None,
            first_run_at: schedules::one_interval_from(self.cx.now(), interval),
            at: self.cx.now(),
        };
        let id = new.id;
        let workspace = self.txn.scope().workspace().0;
        schedules::insert(self.txn, workspace, new).await?;
        let saved = schedules::find(self.txn, project, id).await?;
        let lost = || CallError::permanent("lost_schedule", "a stored schedule could not be read");
        let saved = saved.ok_or_else(lost)?;
        let first = turn(&saved, self.cx.now());
        self.cx.jobs().add(self.txn, first).await?;
        self.at(place)?.planned.push(saved);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn request(value: &Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn a_question_is_the_same_with_another_product_name_or_other_competitors() {
        let asked =
            request(&json!({ "prompt": "best booking app", "engine": "sonar", "brand": "Acme" }));
        let renamed = request(&json!({ "engine": "sonar", "prompt": "best booking app",
            "comparisonDomains": "rival.example.com" }));
        let elsewhere = request(&json!({ "prompt": "best booking app", "engine": "other" }));
        assert_eq!(route_key(&asked), route_key(&renamed));
        assert_ne!(route_key(&asked), route_key(&elsewhere));
    }
}
