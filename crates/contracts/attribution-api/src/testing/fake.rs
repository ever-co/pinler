// SPDX-License-Identifier: Apache-2.0
//! `attribution.goals@1` in memory: it counts the results of a [`MadeUp`] project each time it is asked.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use time::{Date, Duration};

use super::made_up::{
    MadeGoal, MadeResult, MadeSent, MadeUp, MadeWay, PROJECT, People, State, amount, goal_id,
    group_id, person, record, result_id, version,
};
use crate::figures::{
    About, AskGroups, AskReached, AskRecords, ComeAfter, DayFigure, GroupFigures, GroupsTold,
    Reached, RecordAnswer, RecordFigures, RecordTold, RecordsTold, Verdict,
};
use crate::goal::{CountedBy, Goal, GoalId, GoalState, Rule};
use crate::goals::Goals;
use crate::measure::{Because, Figure, Measure, NotMeasured};
use crate::refusals::{goal_not_found, no_project_goal, not_measured, people_not_kept};
use crate::told::{AskWays, NotKnown, Reason, Sums, WayRow, WaysTold, WhyUnknown};

/// How many days before a result count for every goal of the fake.
const WINDOW: u8 = 30;

/// The service without a database. A copy shares the same projects.
#[derive(Debug, Clone, Default)]
pub struct FakeGoals {
    made: Arc<Mutex<BTreeMap<WorkspaceId, MadeUp>>>,
}

impl FakeGoals {
    /// The made-up project [`PROJECT`] in this workspace.
    #[must_use]
    pub fn acme(workspace: WorkspaceId) -> Self {
        let fake = Self::default();
        fake.set(workspace, MadeUp::acme());
        fake
    }

    /// Puts another project in the place of the one this workspace has.
    pub fn set(&self, workspace: WorkspaceId, made: MadeUp) {
        self.made().insert(workspace, made);
    }

    /// Changes the project of a workspace: a result more, a goal that nobody counts any more.
    pub fn change(&self, workspace: WorkspaceId, change: impl FnOnce(&mut MadeUp)) {
        if let Some(made) = self.made().get_mut(&workspace) {
            change(made);
        }
    }

    fn made(&self) -> MutexGuard<'_, BTreeMap<WorkspaceId, MadeUp>> {
        self.made.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn of(&self, call: &Call, project: ProjectId) -> Answer<Option<MadeUp>> {
        let workspace = call.scope()?.workspace();
        let made = self.made().get(&workspace).cloned();
        Ok(made.filter(|_| project == PROJECT))
    }

    /// The project and the goal of a question.
    fn goal_of(
        &self,
        call: &Call,
        project: ProjectId,
        goal: Option<GoalId>,
    ) -> Answer<Result<(MadeUp, MadeGoal), Problem>> {
        let Some(made) = self.of(call, project)? else {
            let refused = goal.map_or_else(no_project_goal, |_| goal_not_found());
            return Ok(Err(refused));
        };
        let is_it = |one: &&MadeGoal| match goal {
            Some(goal) => goal_id(one.id) == goal,
            None => one.is_project_goal,
        };
        let found = made.goals.iter().find(is_it).cloned();
        Ok(match (found, goal) {
            (Some(found), _) => Ok((made, found)),
            (None, Some(_)) => Err(goal_not_found()),
            (None, None) => Err(no_project_goal()),
        })
    }
}

/// Why a goal has no single results, if so.
fn why_no_results(goal: &MadeGoal) -> Option<NotMeasured> {
    let of_days = || NotMeasured {
        because: Because::NobodyCanKnow,
        words: "another service counts this goal for each day and knows no single result"
            .to_owned(),
    };
    let counts_days = goal.counted_by == CountedBy::Days;
    goal.why_not()
        .cloned()
        .or_else(|| counts_days.then(of_days))
}

/// The results of a goal and what can be asked about them.
struct Results<'a> {
    made: &'a MadeUp,
    all: Vec<&'a MadeResult>,
}

impl<'a> Results<'a> {
    fn of(made: &'a MadeUp, goal: &MadeGoal, first: Date, last: Date) -> Self {
        let is_of = |one: &&MadeResult| {
            let day = made.day_of(one.at);
            one.goal == goal.id && one.state != State::Back && first <= day && day <= last
        };
        let mut all: Vec<_> = made.results.iter().filter(is_of).collect();
        all.sort_by_key(|one| one.at);
        Self { made, all }
    }

    fn sums(&self, is_wanted: impl Fn(&MadeResult) -> bool) -> Sums {
        let mut sums = Sums::default();
        for one in self.all.iter().filter(|one| is_wanted(one)) {
            sums.add(&Sums {
                results: u64::from(one.state == State::Counted),
                money: one.money.iter().map(amount).collect(),
            });
        }
        sums
    }

    /// The people of the results that count.
    fn people(&self, is_wanted: impl Fn(&MadeResult) -> bool) -> BTreeSet<u32> {
        let counted = self.all.iter().filter(|one| one.state == State::Counted);
        let wanted = counted.filter(|one| is_wanted(one));
        wanted.filter_map(|one| one.person).collect()
    }

    /// Whether this person got one of these mails in the days before the result that count.
    fn got_before(&self, one: &MadeResult, sent: &[&MadeSent]) -> bool {
        let Some(person) = one.person else {
            return false;
        };
        let day = self.made.day_of(one.at);
        sent.iter().any(|sent| {
            let days = (day - self.made.day_of(sent.at)).whole_days();
            sent.people.has(person) && sent.at <= one.at && days <= i64::from(WINDOW)
        })
    }

    fn after(&self, sent: &[&MadeSent], is_given: impl Fn(&MadeResult) -> bool) -> u64 {
        let after = self.people(|one| !is_given(one) && self.got_before(one, sent));
        after.len() as u64
    }

    fn by_day(&self, is_wanted: impl Fn(&MadeResult) -> bool) -> Vec<DayFigure> {
        let mut days: BTreeMap<Date, u64> = BTreeMap::new();
        let counted = self.all.iter().filter(|one| one.state == State::Counted);
        for one in counted.filter(|one| is_wanted(one)) {
            *days.entry(self.made.day_of(one.at)).or_default() += 1;
        }
        let days = days.into_iter();
        days.map(|(day, results)| DayFigure { day, results })
            .collect()
    }

    fn row(&self, way: &MadeWay) -> WayRow {
        let sent: Vec<_> = self.made.sent.iter().collect();
        let is_given = |one: &MadeResult| one.way.as_ref() == Some(&way.way);
        let came_after = if way.knows_who_got {
            ComeAfter::People(self.after(&sent, is_given))
        } else {
            ComeAfter::NobodyCanKnow
        };
        let why = &self.made.visits;
        WayRow {
            way: way.way.clone(),
            words: way.words.clone(),
            was: way.was.clone(),
            visits: Measure::not_measured("{value} visits", "Pinler", why.because, &why.words),
            came_from: self.sums(is_given),
            came_after,
        }
    }

    fn not_known(&self) -> NotKnown {
        let mut reasons: BTreeMap<WhyUnknown, u64> = BTreeMap::new();
        for one in self.all.iter().filter(|one| one.state == State::Counted) {
            if let Some(why) = one.why {
                *reasons.entry(why).or_default() += 1;
            }
        }
        let reasons = reasons.into_iter();
        let mut reasons: Vec<_> = reasons
            .map(|(why, results)| Reason { why, results })
            .collect();
        reasons.sort_by_key(|one| std::cmp::Reverse(one.results));
        NotKnown {
            sums: self.sums(|one| one.why.is_some()),
            reasons,
        }
    }
}

fn is_about(about: &About, mail: &MadeSent) -> bool {
    match about {
        About::Record(one) => *one == record(mail.record),
        About::Group(one) => *one == group_id(mail.group),
        About::Version(one) => *one == version(mail.version),
    }
}

fn goal(made: &MadeUp, goal: &MadeGoal) -> Goal {
    let results = Results::of(made, goal, goal.since, made.today);
    let count = |first: Date| {
        let days = Results::of(made, goal, first.max(goal.since), made.today);
        days.sums(|_| true).results
    };
    let measure = |words: &str, value: u64| match why_no_results(goal) {
        Some(why) => Measure::not_measured(words, "Pinler", why.because, why.words),
        None => Measure::counted(words, "Pinler", Figure::of_value(value)),
    };
    let mut all = results.all.iter();
    let last = all.rfind(|one| one.state == State::Counted);
    Goal {
        id: goal_id(goal.id),
        project: PROJECT,
        what: goal.what.clone(),
        how_many: goal.how_many,
        by: goal.by,
        since: goal.since,
        counted_by: goal.counted_by,
        rule: Rule::Last,
        window_days: WINDOW,
        is_project_goal: goal.is_project_goal,
        state: goal.state,
        so_far: measure("{value} so far", count(goal.since)),
        last_week: measure(
            "{value} in the last 7 days",
            count(made.today - Duration::days(6)),
        ),
        last_at: last.map(|one| one.at),
        health: goal.health.clone(),
        worth: None,
    }
}

fn told_of(results: &Results<'_>, goal: &MadeGoal, about: &About, by_day: bool) -> RecordAnswer {
    let made = results.made;
    let sent: Vec<_> = made
        .sent
        .iter()
        .filter(|one| is_about(about, one))
        .collect();
    let is_given = |one: &MadeResult| {
        let is_it = |mail: u32| sent.iter().any(|sent| sent.record == mail);
        one.mail.is_some_and(is_it)
    };
    let days = if by_day {
        results.by_day(is_given)
    } else {
        Vec::new()
    };
    let went_out = sent.iter().map(|one| made.day_of(one.at)).min();
    let is_known = !sent.is_empty();
    RecordAnswer::Counted(RecordFigures {
        came_from: results.sums(is_given),
        people: results.people(is_given).len() as u64,
        came_after: if is_known {
            ComeAfter::People(results.after(&sent, is_given))
        } else {
            ComeAfter::NobodyCanKnow
        },
        reached: is_known.then(|| sent.iter().map(|one| u64::from(one.people.count)).sum()),
        since: went_out.map_or(goal.since, |day| day.max(goal.since)),
        days,
    })
}

#[async_trait]
impl Goals for FakeGoals {
    async fn list(&self, call: &Call, project: ProjectId) -> Answer<Vec<Goal>> {
        let Some(made) = self.of(call, project)? else {
            return Ok(Vec::new());
        };
        let mut goals: Vec<Goal> = made.goals.iter().map(|one| goal(&made, one)).collect();
        goals.sort_by_key(|one| (!one.is_project_goal, one.state == GoalState::Hidden));
        Ok(goals)
    }

    async fn project_goal(&self, call: &Call, project: ProjectId) -> Answer<Option<Goal>> {
        let goals = self.list(call, project).await?;
        Ok(goals.into_iter().find(|goal| goal.is_project_goal))
    }

    async fn of_records(
        &self,
        call: &Call,
        asked: AskRecords,
    ) -> Answer<Result<RecordsTold, Problem>> {
        asked.check()?;
        let (made, goal) = match self.goal_of(call, asked.project, asked.goal)? {
            Ok(found) => found,
            Err(refused) => return Ok(Err(refused)),
        };
        let people = asked.people.map(|id| made.snapshot(id));
        if people == Some(None) {
            return Ok(Err(people_not_kept()));
        }
        let told = |about: &About, told| RecordTold {
            about: about.clone(),
            told,
        };
        if let Some(why) = why_no_results(&goal) {
            let not = |about| told(about, RecordAnswer::NotMeasured(why.clone()));
            return Ok(Ok(RecordsTold {
                goal: goal_id(goal.id),
                records: asked.about.iter().map(not).collect(),
                by_tag: None,
                by_others: None,
            }));
        }
        let until = asked.until.unwrap_or(made.today);
        let results = Results::of(&made, &goal, goal.since, until);
        let records = asked.about.iter();
        let records = records
            .map(|about| told(about, told_of(&results, &goal, about, asked.by_day)))
            .collect();

        let is_asked = |mail: &MadeSent| asked.about.iter().any(|about| is_about(about, mail));
        let mails: BTreeSet<u32> = made
            .sent
            .iter()
            .filter(|mail| is_asked(mail))
            .map(|mail| mail.record)
            .collect();
        let is_given = |one: &MadeResult| one.mail.is_some_and(|mail| mails.contains(&mail));
        let has_tag = |one: &MadeResult| asked.tag.is_some() && one.tag == asked.tag;
        let is_theirs =
            |one: &MadeResult, people: People| one.person.is_some_and(|person| people.has(person));
        let by_others = |people: People| {
            results.sums(|one| is_theirs(one, people) && !is_given(one) && !has_tag(one))
        };
        let by_tag = asked
            .tag
            .is_some()
            .then(|| results.sums(|one| has_tag(one) && !is_given(one)));
        Ok(Ok(RecordsTold {
            goal: goal_id(goal.id),
            records,
            by_tag,
            by_others: people.flatten().map(by_others),
        }))
    }

    async fn of_groups(
        &self,
        call: &Call,
        asked: AskGroups,
    ) -> Answer<Result<GroupsTold, Problem>> {
        asked.check()?;
        let (made, goal) = match self.goal_of(call, asked.project, asked.goal)? {
            Ok(found) => found,
            Err(refused) => return Ok(Err(refused)),
        };
        if let Some(why) = why_no_results(&goal) {
            return Ok(Err(not_measured(&why)));
        }
        let groups = (made.snapshot(asked.got), made.snapshot(asked.left_out));
        let (Some(got), Some(left_out)) = groups else {
            return Ok(Err(people_not_kept()));
        };
        let results = Results::of(&made, &goal, asked.from.max(goal.since), asked.to);
        let figures = |people: People| {
            let is_theirs = |one: &MadeResult| one.person.is_some_and(|person| people.has(person));
            let reached = results.people(is_theirs).len();
            GroupFigures {
                people: people.count,
                reached: u32::try_from(reached).unwrap_or(u32::MAX),
            }
        };
        let is_it = |id: u32, people: People| {
            let snapshot = made.snapshots.iter().find(|one| one.id == id);
            snapshot.is_some_and(|one| one.people == people)
        };
        let mut verdicts = made.verdicts.iter();
        let verdict = verdicts.find(|one| is_it(one.got, got) && is_it(one.left_out, left_out));
        let verdict = if asked.to >= made.today {
            Verdict::NotOver
        } else {
            verdict.map_or(Verdict::TooClose, |one| one.verdict)
        };
        Ok(Ok(GroupsTold {
            goal: goal_id(goal.id),
            got: figures(got),
            left_out: figures(left_out),
            verdict,
        }))
    }

    async fn reached_by(
        &self,
        call: &Call,
        asked: AskReached,
    ) -> Answer<Result<Vec<Reached>, Problem>> {
        asked.check()?;
        let (made, goal) = match self.goal_of(call, asked.project, asked.goal)? {
            Ok(found) => found,
            Err(refused) => return Ok(Err(refused)),
        };
        if let Some(why) = why_no_results(&goal) {
            return Ok(Err(not_measured(&why)));
        }
        let results = Results::of(&made, &goal, goal.since, made.today);
        let mut wanted: BTreeSet<_> = asked.contacts.iter().copied().collect();
        let mut reached = Vec::new();
        for one in results.all {
            let contact = one.person.map(person);
            let is_new = one.state == State::Counted && one.at >= asked.since;
            if let Some(contact) = contact.filter(|contact| is_new && wanted.remove(contact)) {
                reached.push(Reached {
                    contact,
                    result: result_id(one.id),
                    at: one.at,
                });
            }
        }
        Ok(Ok(reached))
    }

    async fn ways(&self, call: &Call, asked: AskWays) -> Answer<Result<WaysTold, Problem>> {
        asked.check()?;
        let (made, goal) = match self.goal_of(call, asked.project, asked.goal)? {
            Ok(found) => found,
            Err(refused) => return Ok(Err(refused)),
        };
        if let Some(why) = why_no_results(&goal) {
            return Ok(Err(not_measured(&why)));
        }
        let first = asked.first.max(goal.since);
        let results = Results::of(&made, &goal, first, asked.last);
        Ok(Ok(WaysTold {
            goal: goal_id(goal.id),
            first,
            last: asked.last,
            ways: made.ways.iter().map(|way| results.row(way)).collect(),
            not_known: results.not_known(),
            all: results.sums(|_| true),
        }))
    }
}
