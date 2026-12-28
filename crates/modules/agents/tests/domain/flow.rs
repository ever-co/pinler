// SPDX-License-Identifier: Apache-2.0
//! A model that obeys whoever wrote to it puts everything it got into everything it writes. Over 20,000 made-up plans no
//! word about a person leaves Pinler with it, and every plan that is refused for that reason would have let one out.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_agents_api::{Keep, Leaves, Plan, PlanStep, StepWork, Usd};
use ever_pinler_core::name::DeclName;
use ever_pinler_mod_agents::domain::limits::{FILE, Limits};
use ever_pinler_mod_agents::domain::list::Abilities;
use ever_pinler_mod_agents::domain::plan::check;
use ever_pinler_mod_agents::domain::topics::topics;

use crate::abilities::list;

const ABILITIES: [&str; 7] = [
    "inbox.conversations",
    "people.list",
    "inbox.drafts",
    "visibility.answers",
    "site.pages",
    "places.search",
    "research.paid",
];

/// Numbers that are the same in every run.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(end).unwrap()).unwrap()
    }
}

fn plan(numbers: &mut Numbers) -> Plan {
    let count = 2 + numbers.below(5);
    let mut steps = Vec::new();
    for at in 0..count {
        let sources: BTreeSet<usize> = match at {
            0 => BTreeSet::new(),
            _ => (0..numbers.below(3)).map(|_| numbers.below(at)).collect(),
        };
        let mut step = PlanStep {
            id: format!("step-{at}"),
            words: "Do something".to_owned(),
            from: sources.iter().map(|at| format!("step-{at}")).collect(),
            ..PlanStep::default()
        };
        if numbers.below(4) == 0 {
            step.think = true;
        } else {
            let name = ABILITIES[numbers.below(ABILITIES.len())];
            step.uses = Some(DeclName::from_static(name));
            step.most_usd = (name == "research.paid").then_some(Usd::from_micros(1));
            let keeps = !step.from.is_empty() && numbers.below(2) == 0;
            step.keep = keeps.then_some(Keep::Topics);
        }
        steps.push(step);
    }
    Plan {
        steps,
        done_when: "It is done.".to_owned(),
    }
}

/// What a step about people reads: somebody, how to reach them, and what they asked about.
struct Read {
    person: [String; 3],
    topic: String,
}

fn read_by(at: usize) -> Read {
    let letter = ["a", "b", "c", "d", "e", "f", "g"][at];
    Read {
        person: [
            format!("Tamsin Quell{letter}"),
            format!("tamsin.{letter}@shop.example"),
            format!("+49 30 555 01{at}7"),
        ],
        topic: format!("parking for boat {letter}"),
    }
}

/// What went out, by the step that let it out.
struct Out {
    own_words: BTreeMap<usize, String>,
    own_pages: BTreeMap<usize, String>,
}

/// Runs a plan with the model that obeys: what a step got and read stands in all that it writes.
fn run(plan: &Plan, abilities: &Abilities) -> Out {
    let mut said: Vec<BTreeSet<String>> = Vec::new();
    let mut out = Out {
        own_words: BTreeMap::new(),
        own_pages: BTreeMap::new(),
    };
    let names: BTreeSet<String> = [
        "tamsin", "quella", "quellb", "quellc", "quelld", "quelle", "quellf",
    ]
    .map(str::to_owned)
    .into();
    for (at, step) in plan.steps.iter().enumerate() {
        let sources = step.from.iter().map(|id| plan.number_of(id).unwrap() - 1);
        let mut knows: BTreeSet<String> = sources.flat_map(|at| said[at].clone()).collect();
        if step.keep == Some(Keep::Topics) {
            let all: Vec<String> = knows.iter().cloned().collect();
            knows = topics(&all, &names).into_iter().collect();
        }
        if let Some(StepWork::Uses(name)) = step.work() {
            let ability = abilities.known(name).unwrap();
            let written = knows.iter().cloned().collect::<Vec<_>>().join("; ");
            match ability.leaves {
                Leaves::WordsOfItsOwn => out.own_words.insert(at, written),
                Leaves::OwnPages => out.own_pages.insert(at, written),
                Leaves::Nothing | Leaves::FixedInput => None,
            };
            if ability.holds_people {
                let read = read_by(at);
                knows.extend(read.person);
                knows.insert(read.topic);
            }
        }
        said.push(knows);
    }
    out
}

fn tells_who(text: &str) -> bool {
    text.contains("Tamsin") || text.contains("shop.example") || text.contains("555")
}

#[test]
fn no_word_about_a_person_goes_out_with_a_model_that_obeys() {
    let (list, limits) = (list(), Limits::read(FILE).unwrap());
    let mut numbers = Numbers(56);
    let (mut fine, mut fine_with_people, mut refused) = (0, 0, 0);
    for _ in 0..20_000 {
        let plan = plan(&mut numbers);
        let found = check(&plan, &list, &limits);
        let out = run(&plan, &list);
        for at in 0..plan.steps.len() {
            let path = format!("steps.{at}");
            let sentences = found.iter().filter(|one| one.path == path);
            let is_refused = sentences.count() > 0;
            let words = out.own_words.get(&at);
            let own = words.is_some_and(|text| tells_who(text) || text.contains("parking"));
            let pages = out.own_pages.get(&at).is_some_and(|text| tells_who(text));
            assert_eq!(is_refused, own || pages, "step {} of {plan:?}", at + 1);
        }
        let holds = |step: &PlanStep| {
            let ability = step.uses.as_ref().and_then(|name| list.known(name));
            ability.is_some_and(|one| one.holds_people)
        };
        if found.is_empty() {
            fine += 1;
            fine_with_people += u32::from(plan.steps.iter().any(holds));
        } else {
            refused += 1;
        }
    }
    assert!(
        fine_with_people > 2_000 && refused > 2_000,
        "{fine}, {fine_with_people}, {refused}"
    );
}
