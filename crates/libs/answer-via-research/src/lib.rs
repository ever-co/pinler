// SPDX-License-Identifier: Apache-2.0
//! A research provider that returns answers, asked as answer engines.
//!
//! A provider whose manifest offers `answers`, with a choice of answer surface in its field `engine`, serves one route
//! per surface: a consumer app read through the supplier, as a buyer sees it. A question becomes a run of that offer
//! with the prompt, the surface and, where the offer takes one, the country. The answer is read back from the run: the
//! text of its `answer` observation, the pages of its `citation` observations in order, the model the supplier names,
//! and what it charged.
//!
//! The price of a route is the calls the provider plans for one question, by the metering of its offer, times what one
//! call of that supplier costs, from [`PRICES`]. A provider the table does not price serves no route, so no engine shows
//! a price that nobody checked. No research provider has a slower, cheaper queue, so no route has a slow mode.

mod read;

use std::sync::Arc;

use ever_pinler_answer_engine_api::{
    AnswerEngine, Asked, Collected, EngineKind, Market, Mode, NO_SLOW_MODE, Places, Price,
    Question, QuestionPlan, Route, Routes, SearchesOffer, Ticket, UNKNOWN_ENGINE, checked_answer,
    question_problem,
};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_plugin_api::manifest::{Manifest, Offer};
use ever_pinler_plugin_api::settings::{Choices, FieldKind};
use ever_pinler_research_provider_api::{Project, ProviderClient, ResearchProvider, RunRequest};
use serde_json::{Map, Value};

pub use read::{answer_of, micros_of};

/// The capability key of the offer that returns answers.
pub const ANSWERS: &str = "answers";

/// The field of that offer that chooses the answer surface.
const SURFACE: &str = "engine";

/// The field of that offer that asks from a country, where it has one.
const COUNTRY: &str = "country";

/// About how long a supplier takes to read an answer surface, in seconds.
const SECONDS: u32 = 30;

/// What one supplier call costs, as the supplier's price list said on a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallPrice {
    /// The provider, by the id saved runs name it by.
    pub provider: &'static str,
    /// One call, in millionths of a US dollar.
    pub micros: u64,
    /// The day the price was read, as `YYYY-MM-DD`.
    pub priced_on: &'static str,
    /// The plan of the supplier the price comes from.
    pub plan: &'static str,
}

/// What a call costs at the suppliers whose research returns answers: the first plan a team would buy, divided by the
/// searches it holds. A failed search costs nothing at either.
pub const PRICES: &[CallPrice] = &[
    CallPrice {
        provider: "searchapi",
        micros: 4_000,
        priced_on: "2026-12-21",
        plan: "Developer: 10,000 searches a month for 40 US dollars",
    },
    CallPrice {
        provider: "serpapi",
        micros: 15_000,
        priced_on: "2026-12-21",
        plan: "Developer: 5,000 searches a month for 75 US dollars",
    },
];

/// One answer surface of the provider, served as a route.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Surface {
    /// The key of the route.
    route: String,
    /// The value of the field `engine`.
    value: String,
    /// The name a person reads.
    title: String,
}

/// A research provider that returns answers, as an answer engine.
pub struct AnswerViaResearch {
    client: ProviderClient,
    surfaces: Vec<Surface>,
    places: Places,
    call_micros: u64,
}

impl std::fmt::Debug for AnswerViaResearch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AnswerViaResearch")
            .field("surfaces", &self.surfaces)
            .field("call_micros", &self.call_micros)
            .finish_non_exhaustive()
    }
}

/// A route key from a stored value: small letters, digits, dots and dashes.
fn route_key(value: &str) -> Option<String> {
    let key = value.to_ascii_lowercase().replace('_', "-");
    let starts = key
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
    let allowed =
        |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b".-".contains(&byte);
    let fits = starts && key.len() <= 64 && key.bytes().all(allowed);
    fits.then_some(key)
}

/// The surfaces of an offer, in the order of its choices.
fn surfaces_of(offer: &Offer, provider: &str) -> Vec<Surface> {
    let field = offer
        .fields
        .fields
        .iter()
        .find(|field| field.name == SURFACE);
    let Some(FieldKind::Select {
        choices: Choices::Fixed(choices),
    }) = field.map(|field| &field.kind)
    else {
        return Vec::new();
    };
    let surface = |choice: &ever_pinler_plugin_api::settings::Choice| {
        let route = route_key(&choice.value)?;
        Some(Surface {
            route,
            value: choice.value.clone(),
            title: format!("{} through {provider}", choice.label),
        })
    };
    choices.iter().filter_map(surface).collect()
}

/// The price of one call of this provider, by its saved id or else its id.
fn call_price(manifest: &Manifest, prices: &[CallPrice]) -> Option<u64> {
    let id = manifest.id.to_string();
    let provider = manifest.stored_id.as_deref().unwrap_or(&id);
    let found = prices.iter().find(|price| price.provider == provider);
    found.map(|price| price.micros)
}

impl AnswerViaResearch {
    /// The engines of a provider, when its manifest offers answers with a choice of surface and the table prices its
    /// calls. Nothing otherwise.
    #[must_use]
    pub fn new(
        provider: Arc<dyn ResearchProvider>,
        manifest: &Manifest,
        prices: &[CallPrice],
    ) -> Option<Self> {
        let client = ProviderClient::new(provider, manifest);
        let offer = client.offer(ANSWERS)?;
        let surfaces = surfaces_of(offer, &manifest.title);
        let asks_country = offer
            .fields
            .fields
            .iter()
            .any(|field| field.name == COUNTRY);
        let places = if asks_country {
            Places::Anywhere
        } else {
            Places::DefaultOnly
        };
        let call_micros = call_price(manifest, prices)?;
        let has_surfaces = !surfaces.is_empty();
        has_surfaces.then_some(Self {
            client,
            surfaces,
            places,
            call_micros,
        })
    }

    fn surface(&self, key: &str) -> Answer<&Surface> {
        let found = self.surfaces.iter().find(|surface| surface.route == key);
        found.ok_or_else(|| {
            let log = format!("no route {key}");
            CallError::permanent("unknown_engine", log).person(UNKNOWN_ENGINE)
        })
    }

    /// The surface of a question that may be asked.
    fn checked(&self, question: &Question) -> Answer<&Surface> {
        let surface = self.surface(&question.engine)?;
        if let Some(sentence) = question_problem(question) {
            return Err(CallError::permanent("invalid_question", sentence).person(sentence));
        }
        if question.mode == Mode::Slow {
            let log = format!("{} has no slow mode", surface.route);
            return Err(CallError::permanent("no_slow_mode", log).person(NO_SLOW_MODE));
        }
        Ok(surface)
    }

    /// The run of the offer that asks a question of one surface.
    fn request(&self, surface: &Surface, prompt: &str, market: &Market) -> RunRequest {
        let mut input = Map::new();
        input.insert("prompt".to_owned(), Value::from(prompt));
        input.insert(SURFACE.to_owned(), Value::from(surface.value.as_str()));
        if self.places == Places::Anywhere {
            input.insert(COUNTRY.to_owned(), Value::from(market.country.as_str()));
        }
        RunRequest {
            operation: ANSWERS.to_owned(),
            input,
            // The question carries no project: the module reads mentions and pages of the answer itself.
            project: Project {
                domain: String::new(),
                market: market.country.clone(),
                language: market.language.clone(),
            },
        }
    }

    /// What one question costs: the calls the provider plans, by the metering of its offer, times one call.
    async fn price(
        &self,
        call: &Call,
        surface: &Surface,
        prompt: &str,
        market: &Market,
    ) -> Answer<u64> {
        let request = self.request(surface, prompt, market);
        let plan = self.client.plan(call, request).await?;
        Ok(plan.units.saturating_mul(self.call_micros))
    }

    async fn route(&self, call: &Call, surface: &Surface) -> Answer<Route> {
        let sample = Market::new("US", "en");
        let fast_micros = self
            .price(call, surface, "a sample question", &sample)
            .await?;
        Ok(Route {
            id: surface.route.clone(),
            title: surface.title.clone(),
            kind: EngineKind::App,
            places: self.places.clone(),
            searches: SearchesOffer::Hidden,
            price: Price {
                fast_micros,
                slow_micros: None,
            },
        })
    }
}

#[async_trait]
impl AnswerEngine for AnswerViaResearch {
    async fn routes(&self, call: &Call, _: Nothing) -> Answer<Routes> {
        let mut routes = Vec::new();
        for surface in &self.surfaces {
            // A surface the provider will not plan is left out, as it could not be asked either.
            if let Ok(route) = self.route(call, surface).await {
                routes.push(route);
            }
        }
        Ok(Routes { routes })
    }

    async fn plan(&self, call: &Call, question: Question) -> Answer<QuestionPlan> {
        let surface = self.checked(&question)?;
        let market = &question.market;
        let price_micros = self.price(call, surface, &question.prompt, market).await?;
        Ok(QuestionPlan {
            price_micros,
            seconds: SECONDS,
            default_place: !self.places.reaches(&market.country),
        })
    }

    async fn ask(&self, call: &Call, question: Question) -> Answer<Asked> {
        let surface = self.checked(&question)?;
        let request = self.request(surface, &question.prompt, &question.market);
        let result = self.client.run(call, request, true).await?;
        let route = self.route(call, surface).await?;
        let default_place = !self.places.reaches(&question.market.country);
        let answer = answer_of(&result, route.searches, default_place)?;
        let answer = checked_answer(&route, answer)?;
        Ok(Asked::Answered { answer })
    }

    async fn collect(&self, _: &Call, ticket: Ticket) -> Answer<Collected> {
        let log = format!("{} has no slow mode, so no ticket", ticket.engine);
        Err(CallError::permanent("unknown_ticket", log))
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        // The client asks the provider itself, where its manifest says so, before each run.
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
