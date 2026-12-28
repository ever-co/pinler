// SPDX-License-Identifier: Apache-2.0
//! Presets: one supplier each, with the routes it serves and their prices.

use std::collections::BTreeSet;

use ever_pinler_answer_engine_api::{
    EngineKind, Places, Price, Route, Routes, SearchesOffer, route_problems,
};
use serde::Deserialize;
use url::Url;

/// Tokens a question without search reads: the note of the market and the prompt.
pub const QUESTION_TOKENS: u32 = 200;
/// Tokens a question with search reads, the pages it found included.
pub const SEARCH_QUESTION_TOKENS: u32 = 3_000;
/// Tokens of an answer.
pub const ANSWER_TOKENS: u32 = 800;

/// Seconds an answer takes when the preset says nothing.
const SECONDS: u32 = 20;
/// Seconds an answer with search takes when the preset says nothing.
const SEARCH_SECONDS: u32 = 40;
/// The failures of a supplier that its documentation may promise not to charge for. After a timeout nobody knows.
const MAY_BE_FREE: [u16; 2] = [500, 502];
/// The longest id of a preset or of one of its routes.
const LONGEST_ID: usize = 30;

/// How a route searches the web.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Search {
    /// It does not.
    #[default]
    None,
    /// A search model told the country of the market in `web_search_options`; its pages come in `annotations`.
    WebSearchOptions,
    /// The web plugin of a router, `plugins: [{ id: web }]`; its pages come in `annotations`.
    RouterWeb,
    /// A search tool of the supplier that the route names in `tool`; its pages come in `annotations`.
    SearchTool,
    /// A switch, `enable_search: true`. The answer names no pages.
    EnableSearch,
    /// The tool `web_search` with its results returned beside the answer, in `web_search[]`.
    WebSearchResults,
    /// The tool `web_search` of the responses interface, told the country; its pages come with the message.
    WebSearch,
    /// The tool `web_search` of the responses interface, told the country; it returns its results with its queries.
    SearchResults,
    /// The search tool of the messages interface, its version in `tool`, told the country; it shows its queries.
    WebSearchTool,
    /// A search that grounds the answer and shows its queries; it runs from the supplier's default place.
    GoogleSearch,
}

/// The interface a supplier answers through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wire {
    /// Messages in, choices out, at `chat/completions`, with a bearer key.
    #[default]
    Chat,
    /// Instructions and an input in, output items out, at `responses`, with a bearer key.
    Responses,
    /// A system text and messages in, blocks out, at `messages`, with the key in a header of its own.
    Messages,
    /// Contents in, candidates out, at `models/<model>:generateContent`, with the key in a header of its own.
    Gemini,
}

impl Search {
    const fn kind(self) -> EngineKind {
        match self {
            Self::None => EngineKind::Model,
            _ => EngineKind::ModelSearch,
        }
    }

    const fn offer(self) -> SearchesOffer {
        match self {
            Self::None => SearchesOffer::NotOffered,
            Self::WebSearchTool | Self::GoogleSearch | Self::SearchResults => SearchesOffer::Shown,
            _ => SearchesOffer::Hidden,
        }
    }

    /// A model without search is told the market in a note, and a search model told the country searches from there.
    /// Every other search runs from wherever the supplier runs it.
    const fn places(self) -> Places {
        match self {
            Self::None
            | Self::WebSearchOptions
            | Self::WebSearchTool
            | Self::WebSearch
            | Self::SearchResults => Places::Anywhere,
            _ => Places::DefaultOnly,
        }
    }

    /// Whether a supplier of this interface searches this way.
    const fn fits(self, wire: Wire) -> bool {
        matches!(
            (self, wire),
            (Self::None, _)
                | (
                    Self::WebSearchOptions
                        | Self::RouterWeb
                        | Self::SearchTool
                        | Self::EnableSearch
                        | Self::WebSearchResults,
                    Wire::Chat,
                )
                | (Self::WebSearch | Self::SearchResults, Wire::Responses)
                | (Self::WebSearchTool, Wire::Messages)
                | (Self::GoogleSearch, Wire::Gemini)
        )
    }

    /// Whether the route names its tool.
    const fn names_a_tool(self) -> bool {
        matches!(self, Self::SearchTool | Self::WebSearchTool)
    }

    const fn question_tokens(self) -> u32 {
        match self {
            Self::None => QUESTION_TOKENS,
            _ => SEARCH_QUESTION_TOKENS,
        }
    }
}

/// The prices of a route, as the supplier's own page gives them.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenPrices {
    /// US dollars per million tokens read, which is millionths of a dollar per token.
    pub input: f64,
    /// US dollars per million tokens written.
    pub output: f64,
    /// US dollars per search, where the supplier charges for searches.
    #[serde(default)]
    pub search: f64,
}

impl TokenPrices {
    /// The price of one answer, in millionths of a US dollar: a question and an answer of the usual size, and one
    /// search where the route searches.
    #[must_use]
    pub fn per_answer(&self, search: Search) -> u64 {
        let read = self.input * f64::from(search.question_tokens());
        let written = self.output * f64::from(ANSWER_TOKENS);
        let searched = match search {
            Search::None => 0.0,
            _ => self.search * 1_000_000.0,
        };
        whole_micros(read + written + searched)
    }

    fn are_prices(&self) -> bool {
        [self.input, self.output, self.search]
            .iter()
            .all(|price| price.is_finite() && *price >= 0.0)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a price of at least zero, rounded to whole millionths"
)]
fn whole_micros(micros: f64) -> u64 {
    micros.max(0.0).round() as u64
}

/// One supplier.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    /// Small letters, digits and hyphens; the name of its file and the first part of every route key.
    pub id: String,
    /// The name a person reads.
    pub title: String,
    /// The interface it answers through.
    #[serde(default)]
    pub wire: Wire,
    /// The supplier's page about its interface and prices.
    pub docs: Url,
    /// The day the prices were read from the supplier's own page, `YYYY-MM-DD`.
    pub checked: String,
    /// The address the paths are added to, such as `https://api.example.com/v1`.
    #[serde(default)]
    pub address: Option<Url>,
    /// The credential field that holds the address, for a server the workspace runs itself.
    #[serde(default)]
    pub address_field: Option<String>,
    /// The credential field of the key.
    #[serde(default)]
    pub key_field: Option<String>,
    /// Whether the server answers without a key too.
    #[serde(default)]
    pub key_optional: bool,
    /// The credential field that names the models, one route each, for a server the workspace runs itself.
    #[serde(default)]
    pub models_field: Option<String>,
    /// The routes it serves; none where the models come from `models_field`.
    #[serde(default)]
    pub routes: Vec<PresetRoute>,
}

/// One model of a supplier, asked one way.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetRoute {
    /// Its id within the preset; the route key is `<preset>.<id>`.
    pub id: String,
    /// The name a person reads.
    pub title: String,
    /// The model as the supplier names it.
    pub model: String,
    /// How it searches the web.
    #[serde(default)]
    pub search: Search,
    /// The search tool, for [`Search::SearchTool`].
    #[serde(default)]
    pub tool: Option<String>,
    /// Its prices.
    pub prices: TokenPrices,
    /// About how long an answer takes, in seconds.
    #[serde(default)]
    pub seconds: Option<u32>,
    /// The statuses, of 500 and 502, after which the supplier's documentation says that nothing was charged for the
    /// question. It is asked again after these; after the others its outcome is unknown.
    #[serde(default)]
    pub free_failures: Vec<u16>,
}

impl PresetRoute {
    /// The route as the contract describes it, its key led by the id of the preset.
    #[must_use]
    pub fn route(&self, preset: &str) -> Route {
        let price = Price {
            fast_micros: self.prices.per_answer(self.search),
            slow_micros: None,
        };
        Route {
            id: format!("{preset}.{}", self.id),
            title: self.title.clone(),
            kind: self.search.kind(),
            places: self.search.places(),
            searches: self.search.offer(),
            price,
        }
    }

    /// About how long an answer takes, in seconds.
    #[must_use]
    pub fn seconds(&self) -> u32 {
        let usual = match self.search {
            Search::None => SECONDS,
            _ => SEARCH_SECONDS,
        };
        self.seconds.unwrap_or(usual)
    }

    fn problems(&self, preset: &str, wire: Wire) -> Vec<String> {
        let mut problems = Vec::new();
        let at = format!("{preset}: route {}", self.id);
        if !is_id(&self.id) {
            problems.push(format!("{at}: the id is small letters, digits and hyphens"));
        }
        if self.title.trim().is_empty() || self.model.trim().is_empty() {
            problems.push(format!("{at}: a title and a model are needed"));
        }
        if !self.prices.are_prices() {
            problems.push(format!("{at}: prices are numbers of at least zero"));
        }
        let names_a_tool = self
            .tool
            .as_deref()
            .is_some_and(|tool| !tool.trim().is_empty());
        if names_a_tool != self.search.names_a_tool() {
            problems.push(format!(
                "{at}: a tool is named exactly for the searches `search_tool` and `web_search_tool`"
            ));
        }
        if !self
            .free_failures
            .iter()
            .all(|one| MAY_BE_FREE.contains(one))
        {
            problems.push(format!("{at}: free failures are 500 and 502"));
        }
        if !self.search.fits(wire) {
            problems.push(format!("{at}: this interface does not search that way"));
        }
        problems
    }
}

impl Preset {
    /// The routes of a server the workspace runs itself: one per model it names, separated by commas or lines, free.
    #[must_use]
    pub fn named_routes(&self, models: &str) -> Vec<PresetRoute> {
        let named = models.split([',', '\n']).map(str::trim);
        let named = named.filter(|model| !model.is_empty());
        let mut seen = BTreeSet::new();
        let mut routes = Vec::new();
        for model in named {
            let id = slug(model);
            if id.is_empty() || !seen.insert(id.clone()) {
                continue;
            }
            routes.push(PresetRoute {
                id,
                title: model.to_owned(),
                model: model.to_owned(),
                search: Search::None,
                tool: None,
                prices: TokenPrices {
                    input: 0.0,
                    output: 0.0,
                    search: 0.0,
                },
                seconds: None,
                free_failures: Vec::new(),
            });
        }
        routes
    }

    /// What is wrong with it.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let id = &self.id;
        let mut problems = Vec::new();
        if !is_id(id) {
            problems.push(format!(
                "{id:?}: the id is small letters, digits and hyphens"
            ));
        }
        if self.title.trim().is_empty() {
            problems.push(format!("{id}: a title is needed"));
        }
        if self.docs.scheme() != "https" {
            problems.push(format!("{id}: the page of the docs is an https address"));
        }
        if !is_day(&self.checked) {
            problems.push(format!("{id}: `checked` is a day, YYYY-MM-DD"));
        }
        problems.extend(self.place_problems());
        problems.extend(self.route_problems());
        problems
    }

    fn place_problems(&self) -> Vec<String> {
        let id = &self.id;
        let mut problems = Vec::new();
        match (&self.address, &self.address_field) {
            (Some(address), None) if address.scheme() != "https" => {
                problems.push(format!("{id}: a supplier is asked over https"));
            }
            (Some(_), None) | (None, Some(_)) => {}
            _ => problems.push(format!(
                "{id}: either an address or the field that holds it"
            )),
        }
        let fields = [&self.address_field, &self.key_field, &self.models_field];
        let wrong = fields
            .into_iter()
            .flatten()
            .filter(|field| !is_field(field));
        problems.extend(wrong.map(|field| format!("{id}: {field:?} is no name of a field")));
        if self.key_field.is_none() && self.key_optional {
            problems.push(format!("{id}: an optional key needs its field"));
        }
        if self.key_field.is_none() && self.address_field.is_none() {
            problems.push(format!("{id}: a supplier needs the field of its key"));
        }
        problems
    }

    fn route_problems(&self) -> Vec<String> {
        let id = &self.id;
        let mut problems = Vec::new();
        match (&self.models_field, self.routes.is_empty()) {
            (Some(_), false) => problems.push(format!(
                "{id}: routes come from the models field or the file"
            )),
            (None, true) => problems.push(format!("{id}: it serves no route")),
            _ => {}
        }
        if self.models_field.is_some() && self.address_field.is_none() {
            problems.push(format!(
                "{id}: models are named only for a server the workspace runs"
            ));
        }
        for route in &self.routes {
            problems.extend(route.problems(id, self.wire));
        }
        let routes = Routes {
            routes: self.routes.iter().map(|route| route.route(id)).collect(),
        };
        if !self.routes.is_empty() {
            problems.extend(
                route_problems(&routes)
                    .into_iter()
                    .map(|problem| format!("{id}: {problem}")),
            );
        }
        problems
    }
}

/// Reads the presets of a plugin, each `(name of the file, text)`, and refuses the whole set when one is wrong.
///
/// # Errors
///
/// The problems, each with its file.
pub fn read_presets(files: &[(&str, &str)]) -> Result<Vec<Preset>, String> {
    let mut presets: Vec<Preset> = Vec::new();
    let mut problems = Vec::new();
    for (name, text) in files {
        let preset: Preset = match serde_saphyr::from_str(text) {
            Ok(preset) => preset,
            Err(error) => {
                problems.push(format!("{name}: {error}"));
                continue;
            }
        };
        let file = name.strip_suffix(".yaml").unwrap_or(name);
        if file != preset.id {
            problems.push(format!(
                "{name}: the id {} is not the name of the file",
                preset.id
            ));
        }
        if presets.iter().any(|known| known.id == preset.id) {
            problems.push(format!("{name}: the id {} is there twice", preset.id));
        }
        problems.extend(
            preset
                .problems()
                .into_iter()
                .map(|problem| format!("{name}: {problem}")),
        );
        presets.push(preset);
    }
    if problems.is_empty() {
        Ok(presets)
    } else {
        Err(problems.join("\n"))
    }
}

fn is_id(text: &str) -> bool {
    let starts = text
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase());
    let rest = text
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    starts && rest && text.len() <= LONGEST_ID
}

fn is_field(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
}

fn is_day(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digits = [0, 1, 2, 3, 5, 6, 8, 9];
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && digits.iter().all(|at| bytes[*at].is_ascii_digit())
}

/// A model's name as an id: small letters, digits and hyphens, at most 30 characters.
fn slug(model: &str) -> String {
    let lower = model.to_ascii_lowercase();
    let mapped: String = lower
        .chars()
        .map(|letter| {
            if letter.is_ascii_lowercase() || letter.is_ascii_digit() {
                letter
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = mapped.trim_matches('-');
    let cut: String = trimmed.chars().take(LONGEST_ID).collect();
    let cut = cut.trim_end_matches('-');
    let starts_with_letter = cut
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase());
    if starts_with_letter {
        cut.to_owned()
    } else {
        format!("m-{}", cut.chars().take(LONGEST_ID - 2).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEMO: &str = r"
id: demo
title: Demo
docs: https://docs.example.com/prices
checked: 2026-12-21
address: https://api.example.com/v1
key_field: demo_api_key
routes:
  - id: small
    title: Demo small
    model: demo-small-1
    prices: { input: 0.30, output: 1.20 }
  - id: small-search
    title: Demo small with search
    model: demo-small-1
    search: search_tool
    tool: demo_web_search
    prices: { input: 0.30, output: 1.20, search: 0.01 }
";

    #[test]
    fn a_route_costs_a_question_and_an_answer_of_the_usual_size() {
        let presets = read_presets(&[("demo.yaml", DEMO)]).expect("the demo preset");
        let preset = &presets[0];
        let plain = preset.routes[0].route("demo");
        assert_eq!(plain.id, "demo.small");
        assert_eq!(plain.price.fast_micros, 60 + 960, "200 tokens in, 800 out");
        assert_eq!(
            (plain.kind, plain.places.clone()),
            (EngineKind::Model, Places::Anywhere)
        );
        let searching = preset.routes[1].route("demo");
        assert_eq!(
            searching.price.fast_micros,
            900 + 960 + 10_000,
            "3,000 tokens in and one search"
        );
        assert_eq!(searching.searches, SearchesOffer::Hidden);
        assert_eq!(searching.places, Places::DefaultOnly);
        assert_eq!(preset.routes[1].seconds(), SEARCH_SECONDS);
    }

    #[test]
    fn a_wrong_preset_is_refused_with_its_file() {
        let renamed = read_presets(&[("other.yaml", DEMO)]);
        assert!(
            renamed
                .expect_err("a wrong name")
                .contains("is not the name of the file")
        );
        let plain_http = DEMO.replace("https://api.example.com/v1", "http://api.example.com/v1");
        let refused = read_presets(&[("demo.yaml", &plain_http)]).expect_err("plain http");
        assert!(refused.contains("over https"), "{refused}");
        let no_tool = DEMO.replace("    tool: demo_web_search\n", "");
        let refused = read_presets(&[("demo.yaml", &no_tool)]).expect_err("no tool");
        assert!(refused.contains("search_tool"), "{refused}");
        let timeout = DEMO.replace("    tool:", "    free_failures: [502, 504]\n    tool:");
        let refused = read_presets(&[("demo.yaml", &timeout)]).expect_err("a timeout");
        assert!(refused.contains("free failures"), "{refused}");
        let unknown = DEMO.replace("checked:", "cheked:");
        assert!(read_presets(&[("demo.yaml", &unknown)]).is_err());
    }

    #[test]
    fn a_server_of_the_workspace_serves_the_models_it_names() {
        let local = Preset {
            id: "local".to_owned(),
            title: "Local".to_owned(),
            wire: Wire::Chat,
            docs: Url::parse("https://docs.example.com/local").expect("an address"),
            checked: "2026-12-21".to_owned(),
            address: None,
            address_field: Some("local_address".to_owned()),
            key_field: Some("local_api_key".to_owned()),
            key_optional: true,
            models_field: Some("local_models".to_owned()),
            routes: Vec::new(),
        };
        assert_eq!(local.problems(), Vec::<String>::new());
        let routes = local.named_routes("llama3.2:3b, Qwen2.5 7B Instruct\n, llama3.2:3b,");
        let ids: Vec<&str> = routes.iter().map(|route| route.id.as_str()).collect();
        assert_eq!(ids, ["llama3-2-3b", "qwen2-5-7b-instruct"]);
        assert_eq!(routes[0].route("local").price.fast_micros, 0);
        assert_eq!(slug("7b"), "m-7b");
    }
}
