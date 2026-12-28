// SPDX-License-Identifier: Apache-2.0
//! The seam for answer engines, `answer.engine@1`.
//!
//! An engine is one way of getting an answer to a buyer's question: a model asked without search, a model with its
//! own search, or a consumer app read through a supplier. A plugin serves one or more [`Route`]s. Before a question
//! is asked, [`AnswerEngine::plan`] says its price and how long it takes, with no outside call. The answer comes back
//! exactly as the engine gave it: text, links in order, the searches behind it or the reason they are missing,
//! sponsored blocks and product cards. Nothing here judges it; the module keeps it and works out its figures later.
//!
//! A route with a slow mode answers a slow question with a ticket, and [`AnswerEngine::collect`] fetches the answer
//! later. Prices are in millionths of a US dollar.

mod check;
#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use check::{
    BAD_MARKET, EMPTY_QUESTION, LARGEST_ANSWER, LARGEST_QUESTION, NO_SLOW_MODE, QUESTION_TOO_LONG,
    UNKNOWN_ENGINE, answer_problems, checked_answer, question_problem, route_problems,
};

/// What kind of engine a route is.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EngineKind {
    /// A consumer app, read through a supplier as a buyer sees it.
    App,
    /// A model asked without a search of its own.
    Model,
    /// A model that searches the web before it answers.
    ModelSearch,
}

/// How fast a question is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// At once, at the usual price.
    Fast,
    /// Through a batch or slow queue of the supplier, cheaper, collected later.
    Slow,
}

/// Whether a route shows the web searches behind its answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SearchesOffer {
    /// It shows them.
    Shown,
    /// It searches but keeps the searches to itself.
    Hidden,
    /// It has no way to show them, or does not search.
    NotOffered,
}

/// Where a question is asked from: a country and a language.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub struct Market {
    /// The country, as two capital letters, such as `DE`.
    pub country: String,
    /// The language, such as `de` or `pt-BR`.
    pub language: String,
}

impl Market {
    /// The market of this country and language.
    #[must_use]
    pub fn new(country: &str, language: &str) -> Self {
        Self {
            country: country.to_owned(),
            language: language.to_owned(),
        }
    }
}

/// The countries a route can ask from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "reach", rename_all = "snake_case")]
pub enum Places {
    /// Any country.
    Anywhere,
    /// These countries; any other is asked from the route's default place.
    Countries {
        /// The countries, as two capital letters.
        countries: Vec<String>,
    },
    /// Only its default place, whatever the market asks.
    DefaultOnly,
}

impl Places {
    /// Whether a question for this country is asked from that country.
    #[must_use]
    pub fn reaches(&self, country: &str) -> bool {
        match self {
            Self::Anywhere => true,
            Self::Countries { countries } => countries.iter().any(|one| one == country),
            Self::DefaultOnly => false,
        }
    }
}

/// The price of one answer, in millionths of a US dollar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Price {
    /// Asked at once.
    pub fast_micros: u64,
    /// Asked through the slow queue, for a route that has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slow_micros: Option<u64>,
}

/// One engine a plugin serves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Route {
    /// Its key, unique within the plugin, such as `chat-with-search`.
    pub id: String,
    /// The name a person reads.
    pub title: String,
    /// What kind of engine it is.
    pub kind: EngineKind,
    /// The countries it can ask from.
    pub places: Places,
    /// Whether it shows its searches.
    pub searches: SearchesOffer,
    /// Its price per answer.
    pub price: Price,
}

impl Route {
    /// Whether it has a slow, cheaper mode.
    #[must_use]
    pub const fn has_slow_mode(&self) -> bool {
        self.price.slow_micros.is_some()
    }

    /// The price of one answer in this mode, or nothing when it has no such mode.
    #[must_use]
    pub const fn price_in(&self, mode: Mode) -> Option<u64> {
        match mode {
            Mode::Fast => Some(self.price.fast_micros),
            Mode::Slow => self.price.slow_micros,
        }
    }
}

/// Every route of a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Routes {
    /// The routes, in the order a person sees them.
    pub routes: Vec<Route>,
}

impl Routes {
    /// The route with this key.
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&Route> {
        self.routes.iter().find(|route| route.id == id)
    }
}

/// A question for one route.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Question {
    /// The key of the route.
    pub engine: String,
    /// The question as a buyer asks it, in the language of the market.
    pub prompt: String,
    /// Where it is asked from.
    pub market: Market,
    /// How fast.
    pub mode: Mode,
}

/// What a question will cost and take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct QuestionPlan {
    /// Its price, in millionths of a US dollar.
    pub price_micros: u64,
    /// About how long it takes until the answer is there, in seconds.
    pub seconds: u32,
    /// The route cannot ask from the market's country and asks from its default place.
    pub default_place: bool,
}

/// How the text of an answer is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnswerFormat {
    /// Plain text.
    Plain,
    /// Markdown.
    Markdown,
    /// HTML.
    Html,
}

/// A link of an answer, as the engine returned it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Link {
    /// The address exactly as returned, tracking marks and wrappers included.
    pub url: String,
    /// Its title, where the engine gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// The web searches behind an answer.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Searches {
    /// Whether the engine shows them.
    pub state: SearchesOffer,
    /// The searches it made, in order, when it shows them.
    #[serde(default)]
    pub queries: Vec<String>,
}

impl Searches {
    /// Searches the engine shows.
    #[must_use]
    pub fn shown(queries: &[&str]) -> Self {
        let queries = queries.iter().map(|query| (*query).to_owned()).collect();
        Self {
            state: SearchesOffer::Shown,
            queries,
        }
    }

    /// No searches, for this reason.
    #[must_use]
    pub const fn none(state: SearchesOffer) -> Self {
        Self {
            state,
            queries: Vec::new(),
        }
    }
}

/// A sponsored block inside an answer.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Sponsored {
    /// Its title.
    pub title: String,
    /// The address it leads to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// A product card inside an answer.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ProductCard {
    /// The product's name.
    pub title: String,
    /// The address it leads to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Its price as shown, such as `19.99 EUR`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<String>,
    /// Who sells it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seller: Option<String>,
}

/// An answer, exactly as the engine gave it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct EngineAnswer {
    /// The text. Empty when the engine gave nothing.
    pub text: String,
    /// How it is written.
    pub format: AnswerFormat,
    /// Its links, in the order the engine gave them.
    #[serde(default)]
    pub links: Vec<Link>,
    /// The searches behind it.
    pub searches: Searches,
    /// Sponsored blocks, apart from the links.
    #[serde(default)]
    pub sponsored: Vec<Sponsored>,
    /// Product cards.
    #[serde(default)]
    pub products: Vec<ProductCard>,
    /// The version of the model that answered, where the engine says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_version: Option<String>,
    /// The engine marked the answer as a refusal. Nothing when it gives no such mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<bool>,
    /// What the supplier reported it charged, in millionths of a US dollar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reported_cost_micros: Option<u64>,
    /// It was asked from the route's default place, not from the market's country.
    #[serde(default)]
    pub default_place: bool,
}

impl EngineAnswer {
    /// A plain answer with this text and nothing else.
    #[must_use]
    pub fn plain(text: &str, searches: SearchesOffer) -> Self {
        Self {
            text: text.to_owned(),
            format: AnswerFormat::Plain,
            links: Vec::new(),
            searches: Searches::none(searches),
            sponsored: Vec::new(),
            products: Vec::new(),
            model_version: None,
            refused: None,
            reported_cost_micros: None,
            default_place: false,
        }
    }
}

/// What asking gave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Asked {
    /// The answer.
    Answered {
        /// The answer.
        answer: EngineAnswer,
    },
    /// A slow question was queued; collect it with this ticket.
    Queued {
        /// What `collect` takes.
        ticket: String,
        /// About when to come back, in seconds.
        wait_seconds: u32,
    },
}

/// A slow question to collect.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Ticket {
    /// The key of the route it was asked of.
    pub engine: String,
    /// The ticket `ask` gave.
    pub ticket: String,
}

/// What collecting gave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Collected {
    /// The answer.
    Ready {
        /// The answer.
        answer: EngineAnswer,
    },
    /// Not there yet.
    NotReady {
        /// About when to come back, in seconds.
        wait_seconds: u32,
    },
}

contract! {
    /// An answer engine, connected by a workspace with its own account, or by the operator where the terms of the
    /// supplier allow it.
    ///
    /// `plan` refuses a question with a permanent error and a sentence for a person. An error of `ask` or `collect`
    /// is for the log only: retry later, permanent, or halt when the account cannot work until a person acts.
    pub trait AnswerEngine = "answer.engine" @ 1, Connection {
        /// The engines it serves. It calls nobody.
        fn routes(Nothing) -> Routes as "routes", resend Safe;
        /// The price and time of a question, and whether it is asked from the default place. It calls nobody.
        fn plan(Question) -> QuestionPlan as "plan", resend Safe;
        /// Asks it. A repeat could be paid twice, so a lost answer is never asked again.
        fn ask(Question) -> Asked as "ask", resend Never;
        /// Fetches the answer of a slow question.
        fn collect(Ticket) -> Collected as "collect", resend Safe;
        /// Whether the account is enough, for a plugin whose manifest says that it answers this itself. Every other
        /// plugin answers yes, and the host decides from the credentials alone. It calls nobody.
        fn configured(Nothing) -> bool as "configured", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use serde_json::json;

    use super::*;

    #[test]
    fn a_question_that_could_be_paid_twice_is_never_asked_again() {
        let operations = <dyn AnswerEngine as Contract>::operations();
        let marks: Vec<(&str, Resend)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend))
            .collect();
        let expected = [
            ("routes", Resend::Safe),
            ("plan", Resend::Safe),
            ("ask", Resend::Never),
            ("collect", Resend::Safe),
            ("configured", Resend::Safe),
        ];
        assert_eq!(marks, expected);
        let name = <dyn AnswerEngine as Contract>::CONTRACT.to_string();
        assert_eq!(name, "answer.engine@1");
    }

    #[test]
    fn a_route_says_its_places_and_its_modes() {
        let route: Route = serde_json::from_value(json!({
            "id": "chat",
            "title": "Chat",
            "kind": "model_search",
            "places": { "reach": "countries", "countries": ["DE", "FR"] },
            "searches": "shown",
            "price": { "fast_micros": 12_000 },
        }))
        .expect("a route");
        assert!(route.places.reaches("DE"));
        assert!(!route.places.reaches("US"));
        assert!(!route.has_slow_mode());
        assert_eq!(route.price_in(Mode::Fast), Some(12_000));
        assert_eq!(route.price_in(Mode::Slow), None);
        assert!(Places::Anywhere.reaches("US"));
        assert!(!Places::DefaultOnly.reaches("US"));
    }

    #[test]
    fn an_answer_reads_with_only_what_every_engine_gives() {
        let answer: EngineAnswer = serde_json::from_value(json!({
            "text": "Try Acme.",
            "format": "markdown",
            "searches": { "state": "hidden" },
        }))
        .expect("an answer");
        assert_eq!(answer.links, Vec::new());
        assert_eq!(answer.searches, Searches::none(SearchesOffer::Hidden));
        assert_eq!(answer.refused, None);
        assert!(!answer.default_place);
        let queued = serde_json::to_value(Asked::Queued {
            ticket: "t-1".to_owned(),
            wait_seconds: 60,
        })
        .expect("JSON");
        assert_eq!(
            queued,
            json!({ "state": "queued", "ticket": "t-1", "wait_seconds": 60 })
        );
    }
}
