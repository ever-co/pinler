// SPDX-License-Identifier: Apache-2.0
//! What other modules ask this one to do, `research.runs@1`: start and record runs, read their state, track buyer
//! questions, and show the lists of the research chat.
//!
//! A person who starts a run through another module meets the same refusals as on the pages of this one, because both
//! ways use the same start. What takes the transaction of its caller opens no second connection.

mod lists;
mod questions;
mod records;
#[cfg(test)]
mod tests;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_research_api::{
    ANSWERS, ActionItem, Brief, Estimate, EstimateId, Figures, FiguresAsked, LONGEST_KEY,
    ListAsked, NewestAsked, PreviousAsked, QuestionRoutes, QuestionsAsked, RankEvidence, RecordRun,
    Research, Run, RunHeader, RunId, StartRun, TrackAsked, TrackOutcome, TrackPlan, Watch,
    check_ids, run_not_found,
};

use crate::estimates;
use crate::figures::{self, Of, Window};
use crate::runs::{self, Filters};
use crate::service::{Done, Stop, alone, answered, hold, open, shared};
use crate::starts::{InDemo, Start, start, usable};
use crate::stored::runs::{read, view};
use crate::supplier::Asked;
use crate::tables::estimate;
use crate::{briefs, watches};
use questions::{Tracking, Which, routed};

/// An import records an answer somebody has already, so a schedule cannot ask it again.
const LIVE_ROUTE: &str =
    "Track questions on a live answer route. An import only records an answer you already have.";

pub(crate) struct ResearchService(pub(crate) ModuleContext);

impl ResearchService {
    async fn start(&self, call: &Call, asked: StartRun) -> Done<Run> {
        let length = asked.key.as_ref().map(|key| key.chars().count());
        if length.is_some_and(|length| !(1..=LONGEST_KEY).contains(&length)) {
            let log = "a request key of no or too many characters";
            return Err(CallError::permanent("invalid_key", log).into());
        }
        let opened = open(&self.0, call, asked.project).await?;
        let project = opened.project.clone();
        opened.close().await?;
        let new = Start {
            project,
            key: asked.key.map(|key| format!("module:{key}")),
            asked: Asked {
                provider: asked.provider,
                capability: asked.capability,
                input: asked.input,
            },
        };
        let row = start(&self.0, call, new).await?;
        Ok(view(row)?)
    }

    async fn record(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        record: RecordRun,
    ) -> Done<Nothing> {
        record.check()?;
        let held = shared(record.project);
        let (project, txn) = hold(&self.0, call, transaction, held).await?;
        records::keep(&self.0, txn, &project, record).await?;
        Ok(Nothing {})
    }

    async fn runs(&self, call: &Call, ids: Vec<RunId>) -> Done<Vec<RunHeader>> {
        check_ids(&ids)?;
        let txn = self.0.txn(&call.scope()?).await?;
        let found = records::with_ids(&txn, &ids).await?;
        txn.commit().await?;
        Ok(found)
    }

    async fn rank_evidence(&self, call: &Call, run: RunId) -> Done<RankEvidence> {
        let txn = self.0.txn(&call.scope()?).await?;
        let found = runs::by_id(&txn, run.0).await?;
        txn.commit().await?;
        records::ranks_of(found.ok_or_else(run_not_found)?)
    }

    async fn previous(&self, call: &Call, asked: PreviousAsked) -> Done<Option<RunHeader>> {
        let opened = open(&self.0, call, asked.project).await?;
        let project = asked.project.0;
        let found = records::previous(&opened.txn, project, &asked.series, asked.before).await?;
        opened.close().await?;
        Ok(found)
    }

    async fn newest(&self, call: &Call, asked: NewestAsked) -> Done<Option<Run>> {
        let opened = open(&self.0, call, asked.project).await?;
        let found = records::newest(&opened.txn, asked.project.0, &asked.capability).await?;
        opened.close().await?;
        Ok(found.map(view).transpose()?)
    }

    async fn routes(&self, call: &Call, asked: QuestionsAsked) -> Done<Vec<QuestionRoutes>> {
        asked.check()?;
        let opened = open(&self.0, call, asked.project).await?;
        let which = Which::Asking(&asked.questions);
        let found = routed(&opened.txn, asked.project.0, which).await?;
        opened.close().await?;
        Ok(questions::routes_of(asked.questions, &found))
    }

    async fn pause(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: QuestionsAsked,
    ) -> Done<u64> {
        asked.check()?;
        let held = shared(asked.project);
        let (project, txn) = hold(&self.0, call, transaction, held).await?;
        let which = Which::Asking(&asked.questions);
        let found = routed(txn, project.id.0, which).await?;
        Ok(questions::pause(txn, project.id.0, &found).await?)
    }

    async fn plan(&self, call: &Call, asked: TrackAsked) -> Done<TrackPlan> {
        asked.check()?;
        let none = || CallError::permanent("invalid_tracking", "no question to track");
        let first = asked.requests.first().ok_or_else(none)?;
        let opened = open(&self.0, call, asked.project).await?;
        let which = Which::Of(&asked.provider);
        let found = routed(&opened.txn, asked.project.0, which).await?;
        let project = opened.project.clone();
        opened.close().await?;
        let one = Asked {
            provider: asked.provider.clone(),
            capability: ANSWERS.to_owned(),
            input: first.clone(),
        };
        let supplier = usable(&self.0, call, &one, InDemo::Refused).await?;
        if !supplier.sample_fields(ANSWERS).is_empty() {
            return Err(Problem::bad_request(LIVE_ROUTE).into());
        }
        let kept = estimates::make(&self.0, call, &project, &supplier, one).await?;
        Ok(TrackPlan {
            steps: questions::steps(&asked.requests, &found),
            estimate: estimate_of(kept)?,
        })
    }

    async fn track(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: TrackAsked,
    ) -> Done<TrackOutcome> {
        asked.check()?;
        let held = alone(asked.project);
        let (project, txn) = hold(&self.0, call, transaction, held).await?;
        let which = Which::Of(&asked.provider);
        let tracking = Tracking {
            cx: &self.0,
            txn,
            project: &project,
            asked: &asked,
            routed: routed(txn, project.id.0, which).await?,
        };
        tracking.apply().await
    }

    async fn figures(&self, call: &Call, asked: FiguresAsked) -> Done<Figures> {
        asked.check()?;
        let days = i32::try_from(asked.days).unwrap_or(i32::MAX);
        let opened = open(&self.0, call, asked.project).await?;
        let of = Of {
            project: asked.project.0,
            domain: &opened.project.domain,
        };
        figures::catch_up(&self.0, &opened.txn, of).await?;
        let window = Window::of(days, self.0.now());
        let found = figures::read(&opened.txn, of.project, of.domain, window).await?;
        opened.close().await?;
        Ok(lists::figures_of(found))
    }

    async fn recent_runs(&self, call: &Call, asked: ListAsked) -> Done<Vec<Run>> {
        let page = first_page(asked)?;
        let opened = open(&self.0, call, asked.project).await?;
        let found = runs::page(&opened.txn, asked.project.0, Filters::default(), page).await?;
        opened.close().await?;
        Ok(found.into_iter().map(view).collect::<Answer<_>>()?)
    }

    async fn actions(&self, call: &Call, asked: ListAsked) -> Done<Vec<ActionItem>> {
        let (limit, _) = first_page(asked)?;
        let opened = open(&self.0, call, asked.project).await?;
        let found = lists::actions(&opened.txn, asked.project.0, limit).await?;
        opened.close().await?;
        let found = found.into_iter().map(lists::action_of);
        Ok(found.collect::<Answer<_>>()?)
    }

    async fn watchlist(&self, call: &Call, asked: ListAsked) -> Done<Vec<Watch>> {
        let page = first_page(asked)?;
        let opened = open(&self.0, call, asked.project).await?;
        let found = watches::page(&opened.txn, asked.project.0, page).await?;
        opened.close().await?;
        Ok(found.into_iter().map(lists::watch_of).collect())
    }

    async fn briefs(&self, call: &Call, asked: ListAsked) -> Done<Vec<Brief>> {
        let page = first_page(asked)?;
        let opened = open(&self.0, call, asked.project).await?;
        let found = briefs::page(&opened.txn, asked.project.0, page).await?;
        opened.close().await?;
        Ok(found.into_iter().map(lists::brief_of).collect())
    }
}

/// The first items of a list, as many as were asked for.
fn first_page(asked: ListAsked) -> Answer<(u64, u64)> {
    asked.checked_limit()?;
    Ok((u64::from(asked.limit), 0))
}

fn estimate_of(row: estimate::Model) -> Answer<Estimate> {
    Ok(Estimate {
        id: EstimateId(row.id),
        provider: row.provider_id,
        capability: row.capability,
        series: row.series,
        metered_runs: u8::try_from(row.metered_runs).unwrap_or_default(),
        planned_calls: row
            .planned_calls
            .and_then(|calls| u64::try_from(calls).ok()),
        cost: row.cost.map(|cost| read(row.id, cost)).transpose()?,
        created_at: row.created_at,
    })
}

/// A start is never sent again. When it failed on the way, nobody knows whether the run was stored, so the caller must
/// not take the failure for a run that is not there.
fn never_again(stop: Stop) -> Stop {
    match stop {
        Stop::Failed(error) if error.kind == Failure::Retry => {
            Stop::Failed(CallError::outcome_unknown(error.log))
        }
        other => other,
    }
}

#[async_trait]
impl Research for ResearchService {
    async fn start(&self, call: &Call, asked: StartRun) -> Answer<Result<Run, Problem>> {
        answered(self.start(call, asked).await.map_err(never_again))
    }

    async fn record(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        record: RecordRun,
    ) -> Answer<Result<Nothing, Problem>> {
        answered(self.record(call, transaction, record).await)
    }

    async fn runs(&self, call: &Call, ids: Vec<RunId>) -> Answer<Vec<RunHeader>> {
        match self.runs(call, ids).await {
            Ok(found) => Ok(found),
            Err(Stop::Failed(error)) => Err(error),
            Err(Stop::Refused(problem)) => Err(CallError::permanent("refused", problem.message)),
        }
    }

    async fn rank_evidence(
        &self,
        call: &Call,
        run: RunId,
    ) -> Answer<Result<RankEvidence, Problem>> {
        answered(self.rank_evidence(call, run).await)
    }

    async fn previous_completed(
        &self,
        call: &Call,
        asked: PreviousAsked,
    ) -> Answer<Result<Option<RunHeader>, Problem>> {
        answered(self.previous(call, asked).await)
    }

    async fn newest(
        &self,
        call: &Call,
        asked: NewestAsked,
    ) -> Answer<Result<Option<Run>, Problem>> {
        answered(self.newest(call, asked).await)
    }

    async fn question_routes(
        &self,
        call: &Call,
        asked: QuestionsAsked,
    ) -> Answer<Result<Vec<QuestionRoutes>, Problem>> {
        answered(self.routes(call, asked).await)
    }

    async fn pause(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: QuestionsAsked,
    ) -> Answer<Result<u64, Problem>> {
        answered(self.pause(call, transaction, asked).await)
    }

    async fn plan(&self, call: &Call, asked: TrackAsked) -> Answer<Result<TrackPlan, Problem>> {
        answered(self.plan(call, asked).await)
    }

    async fn track(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: TrackAsked,
    ) -> Answer<Result<TrackOutcome, Problem>> {
        answered(self.track(call, transaction, asked).await)
    }

    async fn figures(&self, call: &Call, asked: FiguresAsked) -> Answer<Result<Figures, Problem>> {
        answered(self.figures(call, asked).await)
    }

    async fn recent_runs(
        &self,
        call: &Call,
        asked: ListAsked,
    ) -> Answer<Result<Vec<Run>, Problem>> {
        answered(self.recent_runs(call, asked).await)
    }

    async fn actions(
        &self,
        call: &Call,
        asked: ListAsked,
    ) -> Answer<Result<Vec<ActionItem>, Problem>> {
        answered(self.actions(call, asked).await)
    }

    async fn watchlist(
        &self,
        call: &Call,
        asked: ListAsked,
    ) -> Answer<Result<Vec<Watch>, Problem>> {
        answered(self.watchlist(call, asked).await)
    }

    async fn briefs(&self, call: &Call, asked: ListAsked) -> Answer<Result<Vec<Brief>, Problem>> {
        answered(self.briefs(call, asked).await)
    }
}
