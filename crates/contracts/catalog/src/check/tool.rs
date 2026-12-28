// SPDX-License-Identifier: Apache-2.0

use std::time::Duration;

use super::{Report, check_page, check_words, fields, is_tool_id, provider};
use crate::{Next, Per, Price, Provider, Request, Runs, Tool, Wait};

const LONGEST_CALL: Duration = Duration::from_mins(5);
const LONGEST_WAIT: Duration = Duration::from_hours(24);
const SHORTEST_PAUSE: Duration = Duration::from_secs(1);

pub(super) fn check(tool: &Tool, service: &Provider, notes: &mut Report) {
    let is_own = is_tool_id(&tool.id) && tool.provider() == service.id;
    let message = format!(
        "must be {}. and a name of small letters, digits and -",
        service.id
    );
    notes.add_unless(is_own, "id", message);
    check_words(&tool.title, &tool.about, "", notes);
    if let Some(docs) = &tool.docs {
        check_page(docs, "docs", notes);
    }
    if let Some(warning) = &tool.warning {
        let length = warning.chars().count();
        let fits = (10..=400).contains(&length);
        notes.add_unless(
            fits,
            "warning",
            "must be a sentence of 10 to 400 characters",
        );
    }
    fields::check(&tool.input, "input", notes);
    check_call(tool, notes);
    let is_map = tool
        .answer
        .job
        .as_ref()
        .is_none_or(serde_json::Value::is_object);
    notes.add_unless(is_map, "answer.job", "must be names with their values");
    check_prices(tool, notes);
    provider::check_rules(&tool.errors, notes);
    if let Some(next) = &tool.next {
        check_next(next, notes);
    }
    if let Some(wait) = &tool.wait {
        check_wait(wait, notes);
    }
    let scopes = service
        .access
        .oauth
        .as_ref()
        .map(|oauth| oauth.scopes.as_slice());
    for scope in &tool.needs {
        let is_asked_for = scopes.unwrap_or_default().contains(scope);
        notes.add_unless(
            is_asked_for,
            "needs",
            format!("{scope} is not in access.oauth.scopes"),
        );
    }
}

fn check_call(tool: &Tool, notes: &mut Report) {
    match (tool.runs, &tool.request) {
        (Runs::Http, Some(request)) => check_request(request, notes),
        (Runs::Mcp, Some(request)) => {
            notes.add_unless(request.call.is_some(), "request.call", "is missing");
        }
        (Runs::Http | Runs::Mcp, None) => notes.add("request", "is missing"),
        (Runs::Native, request) => {
            let is_bare = request.is_none() && tool.next.is_none() && tool.wait.is_none();
            let message = "has no request, next or wait, code of a plugin does that";
            notes.add_unless(is_bare, "runs", message);
        }
    }
}

fn check_request(request: &Request, notes: &mut Report) {
    notes.add_unless(
        request.path.starts_with('/'),
        "request.path",
        "must start with /",
    );
    let is_address = request
        .origin
        .as_ref()
        .is_none_or(|origin| origin.starts_with("https://"));
    notes.add_unless(is_address, "request.origin", "must be https");
    let bodies = [
        request.body.is_some(),
        request.form.is_some(),
        request.parts.is_some(),
        request.raw.is_some(),
    ];
    let count = bodies.into_iter().filter(|is_there| *is_there).count();
    let message = "has one of body, form, parts and raw";
    notes.add_unless(count <= 1, "request", message);
    notes.add_unless(
        request.call.is_none(),
        "request.call",
        "belongs to runs: mcp",
    );
    let is_short = request.at_most.is_none_or(|span| span.0 <= LONGEST_CALL);
    notes.add_unless(
        is_short,
        "request.atMost",
        "must be 5m or less, longer work has wait",
    );
}

fn check_prices(tool: &Tool, notes: &mut Report) {
    notes.add_unless(!tool.price.is_empty(), "price", "is missing");
    for price in &tool.price {
        check_price(price, notes);
    }
}

fn check_price(price: &Price, notes: &mut Report) {
    let is_counted = matches!(price.per, Per::Call | Per::Hit | Per::Row | Per::Unit);
    if is_counted {
        let has_amount = price.amount.is_some_and(|amount| amount > 0.0) && price.unit.is_some();
        notes.add_unless(has_amount, "price", "needs amount and unit");
    }
    let given = [("usd", price.usd), ("eur", price.eur), ("gbp", price.gbp)];
    let given: Vec<(&str, f64)> = given
        .into_iter()
        .filter_map(|(name, amount)| amount.map(|amount| (name, amount)))
        .collect();
    if !is_counted {
        let is_bare = price.amount.is_none() && price.unit.is_none() && given.is_empty();
        let message = "has no amount, unit, usd, eur or gbp when nothing is counted";
        notes.add_unless(is_bare, "price", message);
    }
    let message = "is in one currency: usd, eur or gbp";
    notes.add_unless(given.len() <= 1, "price", message);
    for (name, amount) in given {
        let field = format!("price.{name}");
        notes.add_unless(amount >= 0.0, &field, "must be 0 or more");
        let code = name.to_uppercase();
        let is_same = price.unit.as_deref() != Some(code.as_str()) || price.amount == Some(amount);
        let message = format!("and price.amount differ although the unit is {code}");
        notes.add_unless(is_same, &field, message);
    }
    let counts_many = matches!(price.per, Per::Row | Per::Unit);
    let message = "belongs to a price per row or per unit";
    notes.add_unless(price.most.is_none() || counts_many, "price.most", message);
    if let Some(source) = &price.source {
        check_page(source, "price.source", notes);
    }
}

fn check_next(next: &Next, notes: &mut Report) {
    let ways = [&next.cursor, &next.page, &next.offset, &next.url];
    let count = ways.into_iter().flatten().count();
    notes.add_unless(
        count == 1,
        "next",
        "has one of cursor, page, offset and url",
    );
    let is_paired = next.cursor.is_some() == next.into.is_some();
    notes.add_unless(is_paired, "next", "has cursor and into together");
    let has_step = next.offset.is_none() || next.step.is_some_and(|step| step > 0);
    notes.add_unless(has_step, "next.step", "is missing");
    for place in [&next.into, &next.page, &next.offset].into_iter().flatten() {
        let parts = place.split_once('.');
        let is_place = parts.is_some_and(|(group, name)| {
            matches!(group, "query" | "body" | "form") && !name.is_empty()
        });
        let message = format!("{place} is no place, write it as query.page");
        notes.add_unless(is_place, "next", message);
    }
}

fn check_wait(wait: &Wait, notes: &mut Report) {
    notes.add_unless(
        wait.every.0 >= SHORTEST_PAUSE,
        "wait.every",
        "must be 1s or more",
    );
    notes.add_unless(
        wait.at_most.0 <= LONGEST_WAIT,
        "wait.atMost",
        "must be 24h or less",
    );
    notes.add_unless(
        wait.at_most >= wait.every,
        "wait.atMost",
        "must be longer than every",
    );
}
