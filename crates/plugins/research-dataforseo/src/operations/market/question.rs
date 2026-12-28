// SPDX-License-Identifier: Apache-2.0
//! The question to the index, in the form of the supplier's public documentation (read on 2026-12-24).

use ever_pinler_core::contract::Answer;
use ever_pinler_research_provider_api::RunRequest;
use serde_json::{Value, json};
use time::Date;

use super::{FIRST_DAY, Index, MOST_SITES};
use crate::operations::form::Form;
use crate::operations::offers::{END, PLATFORM, PLATFORMS, START, TOPIC};
use crate::wire::{NO_ROWS, Question, Row, members};

const LONGEST_TOPIC: usize = 250;
/// The index takes longer than a search.
const TIMEOUT_MS: u64 = 125_000;

/// The answers of this platform were collected in one country and one language only.
const OF_ONE_COUNTRY: &str = "chat_gpt";
const ITS_COUNTRY: &str = "United States";
const ITS_COUNTRY_CODE: u64 = 2840;
const ITS_LANGUAGE: &str = "en";

const ONE_COUNTRY: &str = "The supplier ChatGPT index covers the United States in English.";
const OUTSIDE: &str = "Choose a date between August 1, 2025 and today.";
const REVERSED: &str = "Choose an end date on or after the start date.";

/// The question of a run, or a sentence for every field that is wrong. No day after `today` can be asked for.
pub(crate) fn question(index: Index, request: &RunRequest, today: Date) -> Answer<Question> {
    let mut form = Form::new(request);
    let platform = platform(&mut form);
    let (path, asked) = match index {
        Index::Sources => ("target_metrics", topic(&mut form)),
        Index::History => ("historical", months(&mut form, today)),
    };
    let mut body = form.in_market(asked);
    if platform == OF_ONE_COUNTRY && !is_covered(&body) {
        form.check.refuse(ONE_COUNTRY);
    }
    body.insert("platform".to_owned(), json!(platform));
    form.end()?;
    Ok(Question {
        path: format!("ai_optimization/llm_mentions/{path}/live"),
        body,
        timeout_ms: TIMEOUT_MS,
        also: Some(NO_ROWS),
    })
}

/// The platform whose answers are read. The first one is taken when the field is not there.
fn platform(form: &mut Form<'_>) -> &'static str {
    if form.check.value("platform").is_none() {
        return PLATFORMS[0];
    }
    form.check.choice("platform", PLATFORM, &PLATFORMS)
}

/// Whether the place and the language are those of the platform with one country. A place that was refused has its own
/// sentence.
fn is_covered(asked: &Row) -> bool {
    let place = asked
        .get("location_code")
        .or_else(|| asked.get("location_name"));
    let is_its_country = place.is_none_or(|place| match place {
        Value::Null => true,
        Value::String(name) => name == ITS_COUNTRY,
        code => code.as_u64() == Some(ITS_COUNTRY_CODE),
    });
    is_its_country && asked.get("language_code") == Some(&json!(ITS_LANGUAGE))
}

fn topic(form: &mut Form<'_>) -> Row {
    let topic = form.check.text("keyword", TOPIC, LONGEST_TOPIC);
    // The supplier reads escapes and plus signs even inside this field.
    let keyword = topic.replace('%', "%25").replace('+', "%2B");
    let target = json!({
        "keyword": keyword,
        "search_filter": "include",
        "search_scope": ["question"],
        "match_type": "word_match",
    });
    members([
        ("internal_list_limit", json!(MOST_SITES)),
        ("target", json!([target])),
    ])
}

fn months(form: &mut Form<'_>, today: Date) -> Row {
    let target = json!({
        "domain": form.source(),
        "search_filter": "include",
        "search_scope": ["sources"],
        "include_subdomains": true,
    });
    let mut asked = members([("target", json!([target]))]);
    let days =
        [("dateFrom", START), ("dateTo", END)].map(|(name, label)| form.check.day(name, label));
    let is_outside = |day: &Option<Date>| day.is_some_and(|day| day < FIRST_DAY || day > today);
    if days.iter().any(is_outside) {
        form.check.refuse(OUTSIDE);
    } else if let [Some(from), Some(to)] = days
        && from > to
    {
        form.check.refuse(REVERSED);
    }
    for (member, day) in ["date_from", "date_to"].into_iter().zip(days) {
        if let Some(day) = day {
            asked.insert(member.to_owned(), json!(day.to_string()));
        }
    }
    asked
}
