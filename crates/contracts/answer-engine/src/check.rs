// SPDX-License-Identifier: Apache-2.0
//! The rules every plugin and every caller of this contract hold to, in one place.

use std::collections::BTreeSet;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::client::without_zero_characters;

use crate::{EngineAnswer, Places, Question, Route, Routes, SearchesOffer};

/// What a person reads when a question names an engine the plugin does not serve.
pub const UNKNOWN_ENGINE: &str = "This engine is not offered here.";

/// What a person reads when a slow question is asked of a route without a slow mode.
pub const NO_SLOW_MODE: &str = "This engine has no slower, cheaper mode.";

/// What a person reads when the question is empty.
pub const EMPTY_QUESTION: &str = "Enter a question to ask.";

/// What a person reads when the question is too long.
pub const QUESTION_TOO_LONG: &str = "A question has at most 1,000 characters.";

/// What a person reads when the market is not a country and a language.
pub const BAD_MARKET: &str = "Choose a country and a language.";

/// The longest question, in characters.
pub const LARGEST_QUESTION: usize = 1_000;

/// The longest answer text, in characters.
pub const LARGEST_ANSWER: usize = 200_000;

/// The sentence for a question that no engine may be asked, or nothing.
#[must_use]
pub fn question_problem(question: &Question) -> Option<&'static str> {
    let prompt = question.prompt.trim();
    if prompt.is_empty() {
        return Some(EMPTY_QUESTION);
    }
    if prompt.chars().count() > LARGEST_QUESTION {
        return Some(QUESTION_TOO_LONG);
    }
    let country_fits = is_country(&question.market.country);
    let language_fits = is_language(&question.market.language);
    if !country_fits || !language_fits {
        return Some(BAD_MARKET);
    }
    None
}

/// Two capital letters.
fn is_country(text: &str) -> bool {
    text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_uppercase())
}

/// Two or three small letters, with a region of two capitals after a hyphen where there is one.
fn is_language(text: &str) -> bool {
    let (language, region) = match text.split_once('-') {
        Some((language, region)) => (language, Some(region)),
        None => (text, None),
    };
    let language_fits =
        (2..=3).contains(&language.len()) && language.bytes().all(|byte| byte.is_ascii_lowercase());
    language_fits && region.is_none_or(is_country)
}

/// A key of a route: small letters, digits, dots and hyphens, starting with a letter or a digit.
fn is_route_key(text: &str) -> bool {
    let mut bytes = text.bytes();
    let starts = bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
    let rest = bytes.all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.' || byte == b'-'
    });
    starts && rest && text.len() <= 64
}

/// What is wrong with the routes of a plugin.
#[must_use]
pub fn route_problems(routes: &Routes) -> Vec<String> {
    let mut problems = Vec::new();
    if routes.routes.is_empty() {
        problems.push("it serves no route".to_owned());
    }
    let mut seen = BTreeSet::new();
    for route in &routes.routes {
        if !seen.insert(route.id.as_str()) {
            problems.push(format!("the route {} is there twice", route.id));
        }
        problems.extend(one_route_problems(route));
    }
    problems
}

fn one_route_problems(route: &Route) -> Vec<String> {
    let mut problems = Vec::new();
    if !is_route_key(&route.id) {
        problems.push(format!("{:?} is no key of a route", route.id));
    }
    if route.title.trim().is_empty() {
        problems.push(format!("the route {} has no title", route.id));
    }
    if let Places::Countries { countries } = &route.places {
        let wrong = countries.iter().filter(|country| !is_country(country));
        for country in wrong {
            problems.push(format!(
                "the route {} names the country {country:?}",
                route.id
            ));
        }
        if countries.is_empty() {
            problems.push(format!("the route {} names no country", route.id));
        }
    }
    problems
}

/// What is wrong with an answer of a route.
#[must_use]
pub fn answer_problems(route: &Route, answer: &EngineAnswer) -> Vec<String> {
    let mut problems = Vec::new();
    if answer.text.chars().count() > LARGEST_ANSWER {
        problems.push(format!(
            "the text is longer than {LARGEST_ANSWER} characters"
        ));
    }
    let not_web = answer
        .links
        .iter()
        .filter(|link| !is_web_address(&link.url));
    for link in not_web {
        problems.push(format!("the link {:?} is no web address", link.url));
    }
    if answer.searches.state != route.searches {
        let (said, offered) = (answer.searches.state, route.searches);
        problems.push(format!(
            "the searches are {said:?} where the route says {offered:?}"
        ));
    }
    let shown = answer.searches.state == SearchesOffer::Shown;
    if !shown && !answer.searches.queries.is_empty() {
        problems.push("it lists searches it says it does not show".to_owned());
    }
    if answer
        .searches
        .queries
        .iter()
        .any(|query| query.trim().is_empty())
    {
        problems.push("a search is empty".to_owned());
    }
    if route.places == Places::DefaultOnly && !answer.default_place {
        problems.push("a route without places answers from its default place".to_owned());
    }
    problems
}

fn is_web_address(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty())
}

/// The answer when it keeps the rules of its route, else a permanent error for the log. A zero character in a text of it
/// is replaced first: no table takes one, and the answer is paid for.
pub fn checked_answer(route: &Route, answer: EngineAnswer) -> Answer<EngineAnswer> {
    let answer = without_zero_characters(answer);
    let problems = answer_problems(route, &answer);
    if problems.is_empty() {
        return Ok(answer);
    }
    let log = format!("{}: {}", route.id, problems.join("; "));
    Err(CallError::permanent("invalid_answer", log))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AnswerFormat, EngineKind, Link, Market, Mode, Price, Searches};

    fn question(prompt: &str, country: &str, language: &str) -> Question {
        Question {
            engine: "chat".to_owned(),
            prompt: prompt.to_owned(),
            market: Market::new(country, language),
            mode: Mode::Fast,
        }
    }

    fn route() -> Route {
        Route {
            id: "chat".to_owned(),
            title: "Chat".to_owned(),
            kind: EngineKind::ModelSearch,
            places: Places::Anywhere,
            searches: SearchesOffer::Shown,
            price: Price {
                fast_micros: 10_000,
                slow_micros: Some(5_000),
            },
        }
    }

    #[test]
    fn a_question_is_asked_only_with_words_and_a_market() {
        let long = "a".repeat(LARGEST_QUESTION);
        let longer = "a".repeat(LARGEST_QUESTION + 1);
        let cases = [
            (question("best salon app", "DE", "de"), None),
            (question(&long, "BR", "pt-BR"), None),
            (question("  ", "DE", "de"), Some(EMPTY_QUESTION)),
            (question(&longer, "DE", "de"), Some(QUESTION_TOO_LONG)),
            (question("x", "de", "de"), Some(BAD_MARKET)),
            (question("x", "DEU", "de"), Some(BAD_MARKET)),
            (question("x", "DE", "DE"), Some(BAD_MARKET)),
            (question("x", "DE", "pt-br"), Some(BAD_MARKET)),
            (question("x", "DE", "fil"), None),
        ];
        for (asked, expected) in cases {
            assert_eq!(question_problem(&asked), expected, "{asked:?}");
        }
    }

    #[test]
    fn routes_with_one_key_twice_or_a_wrong_country_are_named() {
        let mut twice = route();
        twice.places = Places::Countries {
            countries: vec!["de".to_owned()],
        };
        let routes = Routes {
            routes: vec![route(), twice],
        };
        let problems = route_problems(&routes);
        assert_eq!(
            problems,
            [
                "the route chat is there twice",
                "the route chat names the country \"de\""
            ]
        );
        assert_eq!(
            route_problems(&Routes { routes: vec![] }),
            ["it serves no route"]
        );
        assert_eq!(
            route_problems(&Routes {
                routes: vec![route()]
            }),
            Vec::<String>::new()
        );
    }

    #[test]
    fn an_answer_that_contradicts_its_route_is_refused_for_the_log() {
        let mut answer = EngineAnswer::plain("Try Acme.", SearchesOffer::Hidden);
        answer.format = AnswerFormat::Markdown;
        answer.links = vec![Link {
            url: "mailto:a@example.com".to_owned(),
            title: None,
        }];
        let refused = checked_answer(&route(), answer).expect_err("two problems");
        assert_eq!(refused.code, "invalid_answer");
        assert_eq!(refused.person, None);
        let mut good = EngineAnswer::plain("Try Acme.", SearchesOffer::Shown);
        good.searches = Searches::shown(&["salon app"]);
        good.links = vec![Link {
            url: "https://acme.example.com/?utm_source=x".to_owned(),
            title: Some("Acme".to_owned()),
        }];
        assert_eq!(checked_answer(&route(), good.clone()), Ok(good));
    }

    #[test]
    fn a_zero_character_refuses_no_answer() {
        let mut answer = EngineAnswer::plain("Try\0Acme.", SearchesOffer::Shown);
        answer.searches = Searches::shown(&["salon\0app"]);
        answer.links = vec![Link {
            url: "https://acme.example.com/".to_owned(),
            title: Some("\0Acme".to_owned()),
        }];
        let kept = checked_answer(&route(), answer).expect("an answer");
        assert_eq!(kept.text, "Try\u{fffd}Acme.");
        assert_eq!(kept.searches.queries, ["salon\u{fffd}app"]);
        assert_eq!(kept.links[0].title.as_deref(), Some("\u{fffd}Acme"));
    }
}
