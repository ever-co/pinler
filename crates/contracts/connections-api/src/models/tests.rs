// SPDX-License-Identifier: Apache-2.0
//! Every way a question gets its model, or none.

use ever_pinler_core::contract::Resend;
use serde_json::json;
use time::macros::date;
use uuid::Uuid;

use super::*;

const NEAR: PartId = PartId::from_static("ever.model.near");
const FAR: PartId = PartId::from_static("ever.model.far");
const PROJECT: ProjectId = ProjectId(Uuid::nil());

fn connected() -> Vec<ConnectedModel> {
    let one = |plugin: PartId, title: &str, on_this_computer| ConnectedModel {
        plugin,
        title: title.to_owned(),
        on_this_computer,
    };
    vec![one(FAR, "Far", false), one(NEAR, "Near", true)]
}

fn far(model: &str) -> ModelName {
    ModelName::named(FAR, model)
}

fn first(model: ModelName) -> Choice {
    Choice {
        first: Some(model),
        second: None,
    }
}

fn price(input: u64, output: u64) -> ModelPrice {
    ModelPrice {
        input,
        output,
        written_on: Some(date!(2027 - 03 - 02)),
    }
}

fn chosen(choices: &Choices, ask: &ModelAsk) -> (ModelName, Option<ModelName>, ChosenBy) {
    let answer = choices.choose(ask, &connected()).expect("a model");
    let second = answer.second.map(|second| second.name);
    (answer.first.name, second, answer.chosen_by)
}

#[test]
fn without_a_choice_each_part_asks_what_it_asks_now() {
    let none = Choices::default();
    for work in Work::ALL {
        let ask = ModelAsk::new(work).project(PROJECT);
        let first_one = (ModelName::of(FAR), None, ChosenBy::First);
        assert_eq!(chosen(&none, &ask), first_one, "{work:?}");
        let usual = (far("small"), None, ChosenBy::Usual);
        assert_eq!(chosen(&none, &ask.usual(far("small"))), usual, "{work:?}");
    }
    let nobody = none.choose(&ModelAsk::new(Work::Chat), &[]);
    assert_eq!(nobody, Err(no_model()));
}

#[test]
fn the_project_goes_before_the_workspace_and_every_work_follows_ever_si() {
    let mut choices = Choices::default();
    let ask = ModelAsk::new(Work::Writing)
        .project(PROJECT)
        .usual(far("usual"));
    let steps: [(&str, ChosenBy); 4] = [
        ("workspace-chat", ChosenBy::Workspace),
        ("project-chat", ChosenBy::Project),
        ("workspace-writing", ChosenBy::Workspace),
        ("project-writing", ChosenBy::Project),
    ];
    for (name, by) in steps {
        let line = first(far(name));
        match name {
            "workspace-chat" => choices.workspace.insert(Work::Chat, line),
            "project-chat" => choices.project.insert(Work::Chat, line),
            "workspace-writing" => choices.workspace.insert(Work::Writing, line),
            _ => choices.project.insert(Work::Writing, line),
        };
        assert_eq!(chosen(&choices, &ask), (far(name), None, by));
    }
    let sorting = ModelAsk::new(Work::Sorting).project(PROJECT);
    let follows = (far("project-chat"), None, ChosenBy::Project);
    assert_eq!(chosen(&choices, &sorting), follows);
    let named = ask.named(ModelName::of(NEAR));
    let by_name = (ModelName::of(NEAR), None, ChosenBy::Question);
    assert_eq!(chosen(&choices, &named), by_name);
}

#[test]
fn a_second_one_is_asked_only_when_an_owner_chose_it() {
    let mut choices = Choices::default();
    let line = Choice {
        first: None,
        second: Some(ModelName::of(NEAR)),
    };
    choices.workspace.insert(Work::Writing, line);
    let ask = ModelAsk::new(Work::Writing).project(PROJECT);
    let near = Some(ModelName::of(NEAR));
    assert_eq!(chosen(&choices, &ask).1, near);
    assert_eq!(chosen(&choices, &ModelAsk::new(Work::Sorting)).1, None);
    let named = ask.clone().named(far("small"));
    assert_eq!(chosen(&choices, &named).1, None, "one question, one model");
    let same = ask.clone().usual(ModelName::of(NEAR));
    assert_eq!(chosen(&choices, &same).1, None, "it is the first already");

    choices.project.insert(Work::Writing, first(far("small")));
    assert_eq!(chosen(&choices, &ask).1, None, "the project chose its line");
    choices.project.remove(&Work::Writing);
    choices.allowed = Some(vec![ModelName::of(FAR)]);
    assert_eq!(chosen(&choices, &ask).1, None, "it went off the list");
}

#[test]
fn a_model_off_the_list_is_refused_also_by_its_name() {
    let mut choices = Choices {
        allowed: Some(vec![far("small"), far("large")]),
        ..Choices::default()
    };
    let ask = ModelAsk::new(Work::Chat).project(PROJECT);
    let small = (far("small"), None, ChosenBy::First);
    assert_eq!(chosen(&choices, &ask), small, "the first of the plugin");
    let large = ask.clone().named(far("large"));
    assert_eq!(chosen(&choices, &large).0, far("large"));

    let huge = not_allowed("huge");
    let refused = |choices: &Choices, ask: &ModelAsk| choices.choose(ask, &connected());
    let named = ask.clone().named(far("huge"));
    assert_eq!(refused(&choices, &named), Err(huge.clone()));
    let usual = ask.clone().usual(far("huge"));
    assert_eq!(refused(&choices, &usual), Err(huge.clone()));
    choices.workspace.insert(Work::Chat, first(far("huge")));
    assert_eq!(refused(&choices, &ask), Err(huge.clone()));
    choices.project.insert(Work::Chat, first(far("huge")));
    assert_eq!(refused(&choices, &ask), Err(huge));
    let near = ask.named(ModelName::of(NEAR));
    assert_eq!(refused(&choices, &near), Err(not_allowed("Near")));
    choices.allowed = Some(Vec::new());
    assert_eq!(refused(&choices, &near), Err(not_allowed("Near")));
}

#[test]
fn only_free_ones_means_that_somebody_said_so() {
    let mut choices = Choices {
        only_free: true,
        ..Choices::default()
    };
    let ask = ModelAsk::new(Work::Chat);
    let near = (ModelName::of(NEAR), None, ChosenBy::First);
    assert_eq!(chosen(&choices, &ask), near, "this computer costs nothing");
    let small = ask.clone().named(far("small"));
    let refused = choices.choose(&small, &connected());
    let refused = refused.expect_err("nobody said what it costs");
    assert_eq!(
        (refused.status, refused.code.as_ref()),
        (409, "price_unknown")
    );
    assert_eq!(
        refused.message,
        "This workspace only uses models that cost nothing, and nobody said what small costs. An owner says it in the settings, under Models."
    );
    choices.prices.insert(far("small"), price(0, 1));
    let refused = choices.choose(&small, &connected());
    assert_eq!(refused, Err(costs_money("small")));
    choices.prices.insert(far("small"), price(0, 0));
    assert_eq!(chosen(&choices, &small).0, far("small"));
}

#[test]
fn a_price_is_what_somebody_said_and_never_a_guess() {
    let mut choices = Choices::default();
    let connected = connected();
    assert_eq!(choices.price(&far("small"), &connected), None);
    let near = ModelName::named(NEAR, "any");
    let nothing = choices.price(&near, &connected).expect("a price");
    assert!(nothing.is_nothing() && nothing.written_on.is_none());
    choices.prices.insert(near.clone(), price(1, 2));
    assert_eq!(choices.price(&near, &connected), Some(price(1, 2)));
    let answer = choices.choose(&ModelAsk::new(Work::Chat).named(near), &connected);
    assert_eq!(answer.expect("a model").first.price, Some(price(1, 2)));
}

#[test]
fn an_answer_reads_the_same_after_it_travelled() {
    let answer = ModelAnswer {
        first: ChosenModel {
            name: far("small"),
            price: Some(price(150_000, 600_000)),
        },
        second: None,
        chosen_by: ChosenBy::Project,
    };
    let sent = json!({
        "first": {
            "name": { "plugin": "ever.model.far", "model": "small" },
            "price": { "input": 150_000, "output": 600_000, "written_on": "2027-03-02" },
        },
        "chosen_by": "project",
    });
    assert_eq!(serde_json::to_value(&answer).expect("JSON"), sent);
    let back: ModelAnswer = serde_json::from_value(sent).expect("an answer");
    assert_eq!(back, answer);
    let operations = <dyn Models as contract::Contract>::operations();
    assert_eq!(operations.len(), 1);
    assert_eq!(operations[0].resend, Resend::Safe);
}
