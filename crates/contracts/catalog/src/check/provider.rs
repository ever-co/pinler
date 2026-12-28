// SPDX-License-Identifier: Apache-2.0

use std::collections::HashSet;

use super::fields::is_name;
use super::{Report, check_page, check_words, is_word_id};
use crate::fields::read_pattern;
use crate::{Access, AccessWay, ErrorRule, FieldFormat, Grant, OAuth, Provider, Send};

pub(super) fn check(provider: &Provider, notes: &mut Report) {
    let message = "must be small letters and digits with - between words";
    notes.add_unless(is_word_id(&provider.id), "id", message);
    check_words(&provider.title, &provider.about, "", notes);
    check_page(&provider.home, "home", notes);
    check_page(&provider.docs, "docs", notes);
    check_page(&provider.terms.source, "terms.source", notes);
    notes.add_unless(
        !provider.areas.is_empty(),
        "areas",
        "must name one at least",
    );
    check_origin(provider, notes);
    for origin in &provider.extra_origins {
        let is_plain =
            host_of(origin).is_some_and(|(host, path)| path.is_empty() && has_fixed_end(host));
        let message = format!("{origin} must be https with a host that ends in a fixed domain");
        notes.add_unless(is_plain, "extraOrigins", message);
    }
    check_access(&provider.access, notes);
    check_pace(provider, notes);
    check_rules(&provider.errors, notes);
    if let Some(people) = &provider.people {
        check_page(&people.source, "people.source", notes);
        let message = "must name one source at least, each once";
        let once = people.from.iter().collect::<HashSet<_>>().len() == people.from.len();
        notes.add_unless(once && !people.from.is_empty(), "people.from", message);
    }
    if let Some(probe) = &provider.probe {
        let prefix = format!("{}.", provider.id);
        let is_own = probe.tool.starts_with(&prefix);
        notes.add_unless(is_own, "probe.tool", "must be a tool of the same service");
    }
}

/// The host and the path of an https address, which may hold `${...}` or `*`.
fn host_of(origin: &str) -> Option<(&str, &str)> {
    let rest = origin.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let is_clean = !host.is_empty() && !rest.contains(['@', '?', '#', ' ']);
    is_clean.then_some((host, path))
}

/// Whether nobody but the owner of a domain decides where such a host leads: its last two words are fixed.
fn has_fixed_end(host: &str) -> bool {
    let words: Vec<&str> = host.split('.').collect();
    let mut last = words.iter().rev().take(2);
    words.len() >= 2 && last.all(|word| !word.is_empty() && !word.contains(['$', '*', '{', '}']))
}

fn check_origin(provider: &Provider, notes: &mut Report) {
    let origin = provider.origin.as_str();
    if let Some(name) = origin
        .strip_prefix("${access.")
        .and_then(|rest| rest.strip_suffix('}'))
    {
        let mut fields = provider.access.fields.iter();
        let is_address = fields.any(|field| {
            let is_origin = field.format == Some(FieldFormat::Origin);
            field.id == name && !field.secret && !field.optional && is_origin
        });
        let message =
            format!("needs an open field {name} with format: origin that is not optional");
        notes.add_unless(is_address, "origin", message);
        return;
    }
    let is_fixed = host_of(origin).is_some_and(|(host, _)| has_fixed_end(host));
    let message = "must be https with a host that ends in a fixed domain";
    notes.add_unless(is_fixed, "origin", message);
}

fn check_access(access: &Access, notes: &mut Report) {
    let has_fields = !access.fields.is_empty();
    let has_send = !access.send.is_empty();
    match access.way {
        AccessWay::None => {
            let is_bare = !has_fields && !has_send && access.oauth.is_none() && !access.optional;
            notes.add_unless(is_bare, "access", "has nothing else with way: none");
        }
        AccessWay::Key | AccessWay::Basic => {
            notes.add_unless(has_fields, "access.fields", "is missing");
            notes.add_unless(has_send, "access.send", "is missing");
            notes.add_unless(
                access.oauth.is_none(),
                "access.oauth",
                "belongs to way: oauth",
            );
        }
        AccessWay::Oauth => {
            notes.add_unless(has_send, "access.send", "is missing");
            match &access.oauth {
                Some(oauth) => check_oauth(oauth, access, notes),
                None => notes.add("access.oauth", "is missing"),
            }
        }
    }
    check_access_fields(access, notes);
    for part in &access.send {
        check_send(part, notes);
    }
}

fn check_access_fields(access: &Access, notes: &mut Report) {
    for (place, field) in access.fields.iter().enumerate() {
        let name = format!("access.fields.{}", field.id);
        notes.add_unless(is_name(&field.id), &name, "is no name, write it as apiKey");
        let is_first = access.fields.iter().position(|one| one.id == field.id) == Some(place);
        notes.add_unless(is_first && field.id != "token", &name, "is taken");
        if let Some(pattern) = &field.pattern {
            let can_be_read = read_pattern(pattern).is_ok();
            notes.add_unless(can_be_read, &name, "has a pattern that cannot be read");
        }
    }
}

fn check_oauth(oauth: &OAuth, access: &Access, notes: &mut Report) {
    check_page(&oauth.token, "access.oauth.token", notes);
    match oauth.grant {
        Grant::Person => match &oauth.authorize {
            Some(page) => check_page(page, "access.oauth.authorize", notes),
            None => notes.add("access.oauth.authorize", "is missing"),
        },
        Grant::Account => {
            for name in ["clientId", "clientSecret"] {
                let is_there = access.fields.iter().any(|field| field.id == name);
                let message = format!("needs the field {name} with grant: account");
                notes.add_unless(is_there, "access.fields", message);
            }
        }
    }
}

fn check_send(part: &Send, notes: &mut Report) {
    let places = [&part.header, &part.query, &part.body];
    let named = places.into_iter().flatten().count();
    let is_value =
        named == 1 && part.text.is_some() && part.user.is_none() && part.password.is_none();
    let is_login =
        named == 0 && part.text.is_none() && part.user.is_some() && part.password.is_some();
    let message = "must be one of header, query or body with as, or user with password";
    notes.add_unless(is_value || is_login, "access.send", message);
}

fn check_pace(provider: &Provider, notes: &mut Report) {
    let Some(pace) = &provider.pace else {
        return;
    };
    let rates = [pace.per_second, pace.per_minute, pace.per_day];
    let is_moving = rates
        .into_iter()
        .flatten()
        .all(|rate| rate > 0.0 && rate.is_finite());
    let has_room = pace.at_once != Some(0);
    notes.add_unless(is_moving && has_room, "pace", "must be more than 0");
}

pub(super) fn check_rules(rules: &[ErrorRule], notes: &mut Report) {
    for rule in rules {
        let says_when = rule.status.is_some() || rule.when.is_some();
        notes.add_unless(says_when, "errors", "a rule needs status or when");
    }
}
