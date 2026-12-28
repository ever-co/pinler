// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_attribution_api::testing::conformance::{self, Bench};
use ever_pinler_attribution_api::testing::{FakeGoals, MadeUp, State};
use ever_pinler_attribution_api::{
    AskGroups, AskReached, AskRecords, AskWays, ComeAfter, Goal, Goals, GroupsTold, Reached,
    RecordAnswer, RecordsTold, Sums, Verdict, WaysTold,
};
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{call_in, two_workspaces};
use time::Duration;

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    MixesWorkspaces,
    CountsWhatWasTakenBack,
    CountsAPersonTwice,
    TakesTheDayOfUtc,
    ShowsHiddenGoalsFirst,
    LosesAResult,
    HidesWhatIsNotKnown,
    AddsCurrencies,
    SaysZeroForNobodyKnows,
    CallsUnmeasuredZero,
    CountsDaysNobodyAskedFor,
    ForgetsTheMark,
    KnowsAlwaysWhy,
    SaysMoreThanItKnows,
    TellsTheLastFirst,
}

struct Careless {
    inner: FakeGoals,
    fault: Fault,
}

impl Careless {
    fn has(&self, fault: Fault) -> bool {
        self.fault == fault
    }

    fn call(&self, call: &Call) -> Call {
        if self.has(Fault::MixesWorkspaces) {
            return call_in(&two_workspaces()[0]);
        }
        call.clone()
    }

    /// The project as somebody would keep it who gets this wrong.
    fn spoil(&self, made: &mut MadeUp) {
        match self.fault {
            Fault::CountsWhatWasTakenBack => {
                let back = made
                    .results
                    .iter_mut()
                    .filter(|one| one.state == State::Back);
                back.for_each(|one| one.state = State::Counted);
            }
            Fault::CountsAPersonTwice => {
                let again = made
                    .results
                    .iter_mut()
                    .filter(|one| one.state == State::Again);
                again.for_each(|one| one.state = State::Counted);
            }
            Fault::TakesTheDayOfUtc => made.hours_ahead = 0,
            _ => {}
        }
    }
}

#[async_trait]
impl Goals for Careless {
    async fn list(&self, call: &Call, project: ProjectId) -> Answer<Vec<Goal>> {
        let mut goals = self.inner.list(&self.call(call), project).await?;
        if self.has(Fault::ShowsHiddenGoalsFirst) {
            goals.reverse();
        }
        Ok(goals)
    }

    async fn project_goal(&self, call: &Call, project: ProjectId) -> Answer<Option<Goal>> {
        self.inner.project_goal(&self.call(call), project).await
    }

    async fn of_records(
        &self,
        call: &Call,
        mut asked: AskRecords,
    ) -> Answer<Result<RecordsTold, Problem>> {
        if self.has(Fault::CountsDaysNobodyAskedFor) {
            asked.until = None;
        }
        if self.has(Fault::ForgetsTheMark) && asked.tag.is_some() {
            asked.tag = Some("another".to_owned());
        }
        let mut told = self.inner.of_records(&self.call(call), asked).await?;
        if let Ok(told) = &mut told {
            for one in &mut told.records {
                if let (Fault::SaysMoreThanItKnows, RecordAnswer::Counted(figures)) =
                    (self.fault, &mut one.told)
                {
                    figures.reached.get_or_insert(0);
                }
            }
        }
        Ok(told)
    }

    async fn of_groups(
        &self,
        call: &Call,
        asked: AskGroups,
    ) -> Answer<Result<GroupsTold, Problem>> {
        let mut told = self.inner.of_groups(&self.call(call), asked).await?;
        if let (true, Ok(told)) = (self.has(Fault::KnowsAlwaysWhy), &mut told) {
            told.verdict = Verdict::BecauseOfIt;
        }
        Ok(told)
    }

    async fn reached_by(
        &self,
        call: &Call,
        asked: AskReached,
    ) -> Answer<Result<Vec<Reached>, Problem>> {
        let mut reached = self.inner.reached_by(&self.call(call), asked).await?;
        if let (true, Ok(reached)) = (self.has(Fault::TellsTheLastFirst), &mut reached) {
            reached.reverse();
        }
        Ok(reached)
    }

    async fn ways(&self, call: &Call, asked: AskWays) -> Answer<Result<WaysTold, Problem>> {
        let goal = asked.goal;
        let mut told = self.inner.ways(&self.call(call), asked).await?;
        if let (true, Err(refused)) = (self.has(Fault::CallsUnmeasuredZero), &told)
            && refused.code == "not_measured"
        {
            let nothing = WaysTold {
                goal: goal.expect("the goal"),
                first: time::Date::MIN,
                last: time::Date::MIN,
                ways: Vec::new(),
                not_known: ever_pinler_attribution_api::NotKnown::default(),
                all: Sums::default(),
            };
            return Ok(Ok(nothing));
        }
        if let Ok(told) = &mut told {
            match self.fault {
                Fault::LosesAResult => {
                    for row in &mut told.ways {
                        row.came_from.results = row.came_from.results.saturating_sub(1);
                    }
                }
                Fault::HidesWhatIsNotKnown => {
                    told.all.results -= told.not_known.sums.results;
                    told.not_known = ever_pinler_attribution_api::NotKnown::default();
                }
                Fault::AddsCurrencies => {
                    let all = told.all.money.iter().map(|money| money.micros).sum();
                    told.all.money.truncate(1);
                    told.all
                        .money
                        .iter_mut()
                        .for_each(|money| money.micros = all);
                }
                Fault::SaysZeroForNobodyKnows => {
                    let rows = told.ways.iter_mut();
                    let silent = rows.filter(|row| row.came_after == ComeAfter::NobodyCanKnow);
                    silent.for_each(|row| row.came_after = ComeAfter::People(0));
                }
                _ => {}
            }
        }
        Ok(told)
    }
}

struct FakeBench {
    fake: FakeGoals,
    fault: Fault,
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        Self {
            fake: FakeGoals::default(),
            fault,
        }
    }

    fn careless(&self) -> Careless {
        Careless {
            inner: self.fake.clone(),
            fault: self.fault,
        }
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn service(&self) -> Arc<dyn Goals> {
        Arc::new(self.careless())
    }

    async fn seed(&self, workspace: &Workspace, made: &MadeUp) {
        let mut made = made.clone();
        self.careless().spoil(&mut made);
        self.fake.set(workspace.id, made);
    }
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    conformance::goals(&FakeBench::with(Fault::None)).await;
}

#[tokio::test]
async fn the_suite_notices_each_fault() {
    let faults = [
        Fault::MixesWorkspaces,
        Fault::CountsWhatWasTakenBack,
        Fault::CountsAPersonTwice,
        Fault::TakesTheDayOfUtc,
        Fault::ShowsHiddenGoalsFirst,
        Fault::LosesAResult,
        Fault::HidesWhatIsNotKnown,
        Fault::AddsCurrencies,
        Fault::SaysZeroForNobodyKnows,
        Fault::CallsUnmeasuredZero,
        Fault::CountsDaysNobodyAskedFor,
        Fault::ForgetsTheMark,
        Fault::KnowsAlwaysWhy,
        Fault::SaysMoreThanItKnows,
        Fault::TellsTheLastFirst,
    ];
    for fault in faults {
        let run = tokio::spawn(async move {
            conformance::goals(&FakeBench::with(fault)).await;
        });
        let failed = run.await.is_err_and(|error| error.is_panic());
        assert!(failed, "nobody noticed {fault:?}");
    }
}

#[tokio::test]
async fn a_test_can_change_the_project() {
    let [acme, _] = two_workspaces();
    let goals = FakeGoals::acme(acme.id);
    let project = ever_pinler_attribution_api::testing::PROJECT;
    let so_far = async || {
        let goal = goals.project_goal(&call_in(&acme), project).await;
        goal.expect("an answer").expect("a goal").so_far.value()
    };
    assert_eq!(so_far().await, Some(26));
    goals.change(acme.id, |made| {
        let mut one = made.results[0].clone();
        one.id = 900;
        one.at += Duration::DAY;
        made.results.push(one);
    });
    assert_eq!(so_far().await, Some(27));
}
