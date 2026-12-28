// SPDX-License-Identifier: Apache-2.0
//! Expressions and texts with `${...}`: what they give, and where they stop.
#![allow(clippy::unwrap_used, reason = "a test stops at a value it cannot read")]

use ever_pinler_tool_template::{
    Budget, Expression, ExpressionError, OnWrongType, Shape, Template, TemplateError,
};
use serde_json::{Value, json};

fn ask(text: &str, data: &Value) -> Result<Value, ExpressionError> {
    Expression::read(text)?.ask(data, &Budget::default())
}

fn make(shape: &Value, scope: &Value) -> Option<Value> {
    let shape = Shape::of_request(shape).unwrap();
    shape
        .make(scope, OnWrongType::Skip, &Budget::default())
        .unwrap()
}

#[test]
fn standard_expressions_give_what_the_standard_says() {
    let data = json!({ "people": [{ "name": "Jane", "age": 41 }, { "name": "John", "age": 29 }], "tags": ["a", "b"] });
    assert_eq!(
        ask("people[?age > `30`].name", &data).unwrap(),
        json!(["Jane"])
    );
    assert_eq!(ask("join(', ', tags)", &data).unwrap(), json!("a, b"));
    assert_eq!(ask("length(people)", &data).unwrap(), json!(2));
    assert_eq!(
        ask("max_by(people, &age).name", &data).unwrap(),
        json!("Jane")
    );
    assert_eq!(
        ask("people[*].{who: name}", &data).unwrap(),
        json!([{ "who": "Jane" }, { "who": "John" }])
    );
    assert_eq!(
        ask("sort_by(people, &age)[0].name", &data).unwrap(),
        json!("John")
    );
    assert_eq!(ask("missing.deeper", &data).unwrap(), Value::Null);
}

#[test]
fn a_function_of_the_wrong_kind_is_an_error_in_a_check_and_no_value_in_a_run() {
    let expression = Expression::read("join(',', missing)").unwrap();
    let budget = Budget::default();
    let refused = expression.ask(&json!({}), &budget);
    assert!(
        matches!(refused, Err(ExpressionError::WrongType { .. })),
        "{refused:?}"
    );
    let shape = Shape::of_answer(&json!({ "$from": "join(',', missing)" })).unwrap();
    assert_eq!(
        shape.make(&json!({}), OnWrongType::Skip, &budget).unwrap(),
        None
    );
    assert!(
        shape
            .make(&json!({}), OnWrongType::Refuse, &budget)
            .is_err()
    );
}

#[test]
fn an_expression_that_multiplies_its_answer_runs_out_of_steps() {
    let text = ["[@, @, @, @]"; 16].join(" | ");
    let expression = Expression::read(&text).unwrap();
    let refused = expression.ask(&json!(["x"]), &Budget::of(100_000));
    assert!(
        matches!(refused, Err(ExpressionError::TooMuchWork)),
        "{refused:?}"
    );
    let few = Expression::read(&["[@, @]"; 3].join(" | ")).unwrap();
    assert!(few.ask(&json!(["x"]), &Budget::of(100_000)).is_ok());
}

#[test]
fn a_long_expression_is_refused_before_it_is_read() {
    let long = |length: usize| format!("'{}'", "x".repeat(length - 2));
    assert!(Expression::read(&long(2_000)).is_ok());
    assert!(matches!(
        Expression::read(&long(2_001)),
        Err(ExpressionError::NotValid(_))
    ));
    let deep = format!("a{}", ".a".repeat(201));
    assert!(matches!(
        Expression::read(&deep),
        Err(ExpressionError::NotValid(_))
    ));
}

#[test]
fn a_text_keeps_the_kind_of_a_whole_value() {
    let scope =
        json!({ "input": { "limit": 25, "tags": ["a", "b"], "name": "Jane Roe", "empty": "" } });
    assert_eq!(make(&json!("${input.limit}"), &scope), Some(json!(25)));
    assert_eq!(
        make(&json!("${input.tags}"), &scope),
        Some(json!(["a", "b"]))
    );
    assert_eq!(
        make(&json!("Name: ${input.name}"), &scope),
        Some(json!("Name: Jane Roe"))
    );
    assert_eq!(make(&json!("${input.empty}"), &scope), None);
    assert_eq!(
        make(&json!("$${input.name}"), &scope),
        Some(json!("${input.name}"))
    );
}

#[test]
fn what_has_no_value_is_left_out_and_what_was_written_empty_stays() {
    let scope = json!({ "input": { "name": "Jane" } });
    let shape = json!({ "who": "${input.name}", "where": { "city": "${input.city}" }, "tags": [], "plain": {} });
    assert_eq!(
        make(&shape, &scope),
        Some(json!({ "who": "Jane", "tags": [], "plain": {} }))
    );
}

#[test]
fn a_list_cannot_stand_inside_a_text() {
    let template = Template::read("tags: ${input.tags}").unwrap();
    let refused = template.fill(&json!({ "input": { "tags": ["a"] } }));
    assert!(
        matches!(refused, Err(TemplateError::NotText(_))),
        "{refused:?}"
    );
}

#[test]
fn names_deeper_than_eight_are_refused() {
    assert!(Template::read("${a.b.c.d.e.f.g.h}").is_ok());
    assert!(Template::read("${a.b.c.d.e.f.g.h.i}").is_err());
}

#[test]
fn computed_values_convert_in_order() {
    let scope = json!({ "score": 87, "at": 1_797_757_200, "site": "https://www.Example.com/about", "sort": "newest", "n": "12.5" });
    let made = |shape: Value| {
        Shape::of_answer(&shape)
            .unwrap()
            .make(&scope, OnWrongType::Skip, &Budget::default())
            .unwrap()
    };
    assert_eq!(
        made(json!({ "$from": "score", "$times": 0.01 })),
        Some(json!(0.87))
    );
    assert_eq!(
        made(json!({ "$from": "at", "$as": "date" })),
        Some(json!("2026-12-20T09:00:00Z"))
    );
    assert_eq!(
        made(json!({ "$from": "at", "$as": "day" })),
        Some(json!("2026-12-20"))
    );
    assert_eq!(
        made(json!({ "$from": "'2026-12-20T10:00:00+01:00'", "$as": "seconds" })),
        Some(json!(1_797_757_200))
    );
    assert_eq!(
        made(json!({ "$from": "site", "$as": "domain" })),
        Some(json!("example.com"))
    );
    assert_eq!(
        made(json!({ "$from": "'not a domain'", "$as": "domain" })),
        None
    );
    assert_eq!(
        made(json!({ "$from": "sort", "$words": { "newest": "date_desc", "*": "relevance" } })),
        Some(json!("date_desc"))
    );
    assert_eq!(
        made(json!({ "$from": "'other'", "$words": { "newest": "date_desc" } })),
        None
    );
    assert_eq!(
        made(json!({ "$from": "n", "$as": "integer" })),
        Some(json!(13))
    );
    assert_eq!(
        made(json!({ "$from": "sort", "$as": "upper" })),
        Some(json!("NEWEST"))
    );
}
