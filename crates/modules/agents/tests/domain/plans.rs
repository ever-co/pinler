// SPDX-License-Identifier: Apache-2.0
//! 60 stored plans: which can run, what is wrong with the others, and what they cost.

use ever_pinler_agents_api::{Plan, PlanStep, StepWork, Usd};
use ever_pinler_connections_api::models::ModelPrice;
use ever_pinler_mod_agents::domain::cost::{cost_of, most_of_a_question};
use ever_pinler_mod_agents::domain::limits::{FILE, Limits};
use ever_pinler_mod_agents::domain::plan::check;
use serde::Deserialize;

use crate::abilities::list;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    name: String,
    steps: Vec<PlanStep>,
    questions: Option<u32>,
    most: Option<u64>,
    at: Option<String>,
    says: Option<String>,
}

const PRICE: ModelPrice = ModelPrice {
    input: 3_000_000,
    output: 15_000_000,
    written_on: None,
};

fn stored() -> Vec<(Stored, Plan)> {
    let stored: Vec<Stored> = serde_saphyr::from_str(include_str!("plans.yaml")).unwrap();
    let plans = stored.into_iter().map(|mut one| {
        let plan = Plan {
            steps: std::mem::take(&mut one.steps),
            done_when: "Every step is done.".to_owned(),
        };
        (one, plan)
    });
    plans.collect()
}

#[test]
fn a_broken_plan_gets_one_sentence_at_one_place_and_the_others_none() {
    let (list, limits) = (list(), Limits::read(FILE).unwrap());
    let all = stored();
    let broken = all.iter().filter(|(one, _)| one.says.is_some()).count();
    assert_eq!((all.len(), broken), (60, 30));
    for (one, plan) in all {
        let found = check(&plan, &list, &limits).into_iter();
        let found: Vec<_> = found.map(|one| (one.path, one.message)).collect();
        let expected: Vec<_> = one.at.zip(one.says).into_iter().collect();
        assert_eq!(found, expected, "{}", one.name);
    }
}

/// What a run sets aside when everything is as long as it can be: before each question the most this question costs, before
/// the first use of a paid service the amount of its step. It is written here a second time, as a run goes about it.
fn longest_run(plan: &Plan, limits: &Limits) -> (u32, u64) {
    let longest_text =
        usize::try_from(limits.question.units * limits.question.text_of_a_unit).unwrap();
    let mut asked = 0;
    let mut aside = 0;
    let mut ask = || {
        asked += 1;
        aside += most_of_a_question(
            limits.units_of(longest_text),
            limits.question.answer_units.into(),
            PRICE,
        );
    };
    let mut services = 0;
    for step in &plan.steps {
        match step.work().unwrap() {
            StepWork::Uses(_) => {
                let mut left = step.times();
                while left > 0 {
                    ask();
                    left -= left.min(limits.question.calls_at_once);
                }
                ask();
            }
            StepWork::Thinks => ask(),
            StepWork::Waits(_) => {}
        }
        services += step.most_usd.map_or(0, Usd::micros);
    }
    (asked, aside + services)
}

#[test]
fn a_plan_costs_what_its_longest_run_sets_aside() {
    let limits = Limits::read(FILE).unwrap();
    let a_question = u64::from(limits.question.units + limits.question.answer_units);
    let mut seen = 0;
    for (one, plan) in stored() {
        let Some((questions, most)) = one.questions.zip(one.most) else {
            continue;
        };
        seen += 1;
        let cost = cost_of(&plan, Some(PRICE), &limits);
        assert_eq!(
            (cost.sum.questions, cost.sum.most),
            (questions, Some(most)),
            "{}",
            one.name
        );
        assert_eq!(
            longest_run(&plan, &limits),
            (questions, most),
            "{}",
            one.name
        );
        assert_eq!(
            cost.sum.units,
            u64::from(questions) * a_question,
            "{}",
            one.name
        );
        let steps: u64 = cost.steps.iter().filter_map(|step| step.most).sum();
        assert_eq!(steps, most, "{}: the steps are the sum", one.name);

        let unknown = cost_of(&plan, None, &limits);
        assert_eq!(unknown.sum.most.is_none(), questions > 0, "{}", one.name);
        assert_eq!(unknown.sum.units, cost.sum.units, "{}", one.name);
    }
    assert_eq!(seen, 30);
}

#[test]
fn the_smallest_question_still_costs_something() {
    let cheap = ModelPrice {
        input: 1,
        output: 1,
        written_on: None,
    };
    assert_eq!(most_of_a_question(1, 0, cheap), 1);
    assert_eq!(most_of_a_question(0, 0, cheap), 0);
    assert_eq!(most_of_a_question(1_000_000, 0, cheap), 1);
    assert_eq!(most_of_a_question(1_000_000, 1, cheap), 2);
    let most = most_of_a_question(u64::MAX, u64::MAX, PRICE);
    assert_eq!(most, u64::MAX, "a sum that is too large stays the largest");
}
