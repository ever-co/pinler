// SPDX-License-Identifier: Apache-2.0
//! Search over the jobs and tools of a catalog, in memory: words, area, price and whether a key is needed.
//!
//! Every word asked must be found. A word found in a title weighs most, one in the other words people use for it next,
//! one in a description least. Words are compared without case and plural, and a word of three letters or more also
//! finds the words it starts.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use ever_pinler_catalog_api::{AccessWay, Catalog, Money, Per, Provider, Rates, Tool};

/// Words that say nothing about a tool.
const SAY_NOTHING: [&str; 18] = [
    "a", "an", "and", "at", "by", "for", "from", "i", "in", "is", "me", "my", "of", "on", "or",
    "the", "to", "with",
];
const IN_TITLE: u32 = 3;
const IN_WORDS: u32 = 2;
const IN_TEXT: u32 = 1;

/// What somebody looks for.
#[derive(Debug, Clone, Default)]
pub(crate) struct Asked {
    /// The words.
    pub(crate) words: String,
    /// Only this area.
    pub(crate) area: Option<String>,
    /// Only what costs at most this much in US dollars for one call, one hit or one row.
    pub(crate) most_usd: Option<f64>,
    /// Only what works without a key.
    pub(crate) keyless: bool,
    /// The rates of the day, to compare prices in euros and pounds in US dollars.
    pub(crate) rates: Rates,
}

/// The words of a job or a tool, by weight.
#[derive(Debug, Default)]
struct Words(BTreeMap<String, u32>);

impl Words {
    fn add(&mut self, text: &str, weight: u32) {
        for word in words_of(text) {
            let kept = self.0.entry(word).or_default();
            *kept = (*kept).max(weight);
        }
    }

    /// The weight of a word asked, or nothing when it is not there.
    fn weight(&self, asked: &str) -> Option<u32> {
        let exact = self.0.get(asked).copied();
        let starts = || {
            let longer = self.0.range(asked.to_owned()..);
            let starting = longer.take_while(|(word, _)| word.starts_with(asked));
            starting.map(|(_, weight)| *weight).max()
        };
        exact.or_else(|| (asked.len() >= 3).then(starts).flatten())
    }

    /// The score of every word asked together, or nothing when one is missing.
    fn score(&self, asked: &[String]) -> Option<u32> {
        asked.iter().map(|word| self.weight(word)).sum()
    }
}

#[derive(Debug)]
struct ToolEntry {
    id: String,
    areas: Vec<String>,
    keyless: bool,
    /// What one call, one hit or one row costs, in the currency of the service.
    prices: Vec<Option<Money>>,
    words: Words,
}

impl ToolEntry {
    fn cost(&self, rates: &Rates) -> Option<f64> {
        in_usd(&self.prices, rates)
    }
}

#[derive(Debug)]
struct JobEntry {
    id: String,
    area: String,
    tools: Vec<usize>,
    words: Words,
}

/// The words of every job and tool of a catalog.
#[derive(Debug, Default)]
pub(crate) struct Index {
    tools: Vec<ToolEntry>,
    jobs: Vec<JobEntry>,
}

impl Index {
    /// Reads the words of a catalog.
    pub(crate) fn of(catalog: &Catalog) -> Self {
        let tools: Vec<ToolEntry> = catalog
            .tools
            .values()
            .map(|tool| tool_entry(catalog, tool))
            .collect();
        let jobs = catalog.jobs.values().map(|job| {
            let mut words = Words::default();
            words.add(&job.title, IN_TITLE);
            words.add(&job.id.replace('.', " "), IN_WORDS);
            for said in job.words.iter().chain(&job.asks) {
                words.add(said, IN_WORDS);
            }
            words.add(&job.about, IN_TEXT);
            if let Some(area) = catalog.areas.get(&job.area) {
                words.add(&area.title, IN_TEXT);
            }
            let doing = tools.iter().enumerate();
            let doing = doing.filter(|(_, tool)| {
                catalog
                    .tools
                    .get(&tool.id)
                    .and_then(|tool| tool.does.as_deref())
                    == Some(job.id.as_str())
            });
            JobEntry {
                id: job.id.clone(),
                area: job.area.clone(),
                tools: doing.map(|(at, _)| at).collect(),
                words,
            }
        });
        let jobs = jobs.collect();
        Self { tools, jobs }
    }

    /// The tools that fit, the best first.
    pub(crate) fn tools(&self, asked: &Asked) -> Vec<&str> {
        let words = asked_words(&asked.words);
        let fitting = self.tools.iter().filter(|tool| fits(tool, asked));
        let mut scored: Vec<(u32, &ToolEntry)> = fitting
            .filter_map(|tool| tool.words.score(&words).map(|score| (score, tool)))
            .collect();
        scored.sort_by(|(one, first), (other, second)| {
            other
                .cmp(one)
                .then_with(|| better(first, second, &asked.rates))
        });
        scored
            .into_iter()
            .map(|(_, tool)| tool.id.as_str())
            .collect()
    }

    /// The jobs that fit, the best first. A job fits a price or the wish for no key when one of its tools does.
    pub(crate) fn jobs(&self, asked: &Asked) -> Vec<&str> {
        let words = asked_words(&asked.words);
        let in_area = |job: &&JobEntry| asked.area.as_ref().is_none_or(|area| *area == job.area);
        let unfiltered = Asked {
            area: None,
            ..asked.clone()
        };
        let has_tool = |job: &&JobEntry| {
            let is_open = !asked.keyless && asked.most_usd.is_none();
            is_open
                || job.tools.iter().any(|at| {
                    self.tools
                        .get(*at)
                        .is_some_and(|tool| fits(tool, &unfiltered))
                })
        };
        let fitting = self.jobs.iter().filter(in_area).filter(has_tool);
        let mut scored: Vec<(u32, &JobEntry)> = fitting
            .filter_map(|job| job.words.score(&words).map(|score| (score, job)))
            .collect();
        scored.sort_by(|(one, first), (other, second)| {
            other.cmp(one).then_with(|| first.id.cmp(&second.id))
        });
        scored.into_iter().map(|(_, job)| job.id.as_str()).collect()
    }
}

fn tool_entry(catalog: &Catalog, tool: &Tool) -> ToolEntry {
    let provider = catalog.provider_of(tool);
    let job = catalog.job_of(tool);
    let mut words = Words::default();
    words.add(&tool.title, IN_TITLE);
    words.add(&tool.id.replace(['.', '-'], " "), IN_WORDS);
    for said in &tool.words {
        words.add(said, IN_WORDS);
    }
    words.add(&tool.about, IN_TEXT);
    let mut areas = provider.map_or_default(|provider| provider.areas.clone());
    if let Some(job) = &job {
        words.add(&job.title, IN_WORDS);
        for said in job.words.iter().chain(&job.asks) {
            words.add(said, IN_WORDS);
        }
        words.add(&job.about, IN_TEXT);
        if !job.area.is_empty() {
            areas.push(job.area.clone());
        }
    }
    if let Some(provider) = provider {
        words.add(&provider.title, IN_WORDS);
    }
    for area in &areas {
        if let Some(area) = catalog.areas.get(area) {
            words.add(&area.title, IN_TEXT);
        }
    }
    ToolEntry {
        id: tool.id.clone(),
        areas,
        keyless: provider.is_some_and(is_keyless),
        prices: counted(tool),
        words,
    }
}

/// Whether a service can be called without a key of the workspace.
pub(crate) fn is_keyless(provider: &Provider) -> bool {
    provider.access.way == AccessWay::None || provider.access.optional
}

/// What one call, one hit or one row costs at the least, in US dollars, when the catalog says it and a price in another
/// currency has its rate of the day. Plans and contracts are not counted: they are paid for anyway.
pub(crate) fn cost_of(tool: &Tool, rates: &Rates) -> Option<f64> {
    in_usd(&counted(tool), rates)
}

/// The prices of a tool that are counted, each in the currency of its service.
fn counted(tool: &Tool) -> Vec<Option<Money>> {
    let counted = tool
        .price
        .iter()
        .filter(|price| matches!(price.per, Per::Call | Per::Hit | Per::Row | Per::Unit));
    counted.map(ever_pinler_catalog_api::Price::money).collect()
}

/// Prices added up in US dollars. One without an amount or without a rate leaves the sum unknown, never smaller.
fn in_usd(prices: &[Option<Money>], rates: &Rates) -> Option<f64> {
    let each = prices
        .iter()
        .map(|money| money.and_then(|money| rates.in_usd(money)));
    each.sum()
}

fn fits(tool: &ToolEntry, asked: &Asked) -> bool {
    let in_area = asked
        .area
        .as_ref()
        .is_none_or(|area| tool.areas.contains(area));
    let key_fits = !asked.keyless || tool.keyless;
    let price_fits = asked
        .most_usd
        .is_none_or(|most| tool.cost(&asked.rates).is_some_and(|cost| cost <= most));
    in_area && key_fits && price_fits
}

/// Of two tools that fit as well, the one without a key first, then the cheaper one, then by name.
fn better(first: &ToolEntry, second: &ToolEntry, rates: &Rates) -> Ordering {
    let by_key = second.keyless.cmp(&first.keyless);
    let by_cost = match (first.cost(rates), second.cost(rates)) {
        (Some(one), Some(other)) => one.total_cmp(&other),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    };
    by_key.then(by_cost).then_with(|| first.id.cmp(&second.id))
}

fn asked_words(text: &str) -> Vec<String> {
    let words = words_of(text);
    words
        .filter(|word| !SAY_NOTHING.contains(&word.as_str()))
        .collect()
}

fn words_of(text: &str) -> impl Iterator<Item = String> {
    let parts = text.split(|letter: char| !letter.is_alphanumeric());
    parts
        .filter(|part| !part.is_empty())
        .map(|part| stem(&part.to_lowercase()))
}

/// The word without its plural.
fn stem(word: &str) -> String {
    if word.len() > 4
        && let Some(base) = word.strip_suffix("ies")
    {
        return format!("{base}y");
    }
    let hissing = ["sses", "xes", "ches", "shes"];
    if let Some(ending) = hissing.iter().find(|ending| word.ends_with(*ending)) {
        let base = &word[..word.len() - ending.len()];
        return format!("{base}{}", &ending[..ending.len() - 2]);
    }
    let is_plural = word.len() > 3 && word.ends_with('s') && !word.ends_with("ss");
    let base = if is_plural {
        &word[..word.len() - 1]
    } else {
        word
    };
    base.to_owned()
}

#[cfg(test)]
mod tests {
    use ever_pinler_catalog_api::{Currency, read_tool};

    use super::*;

    /// A tool whose service sets its prices in euros.
    const IN_EUROS: &str = r"
kind: tool
version: 1
id: beta.company-search
does: company.profile.search
title: Search for companies
about: Lists companies by trade.
docs: https://beta.test/docs/search
effect: read
input: { type: object, properties: { trade: { type: string } } }
request: { method: GET, path: /companies }
answer: { form: json, rows: results }
price: { per: row, amount: 1, unit: credit, eur: 0.5, source: https://beta.test/pricing, checked: 2026-12-20 }
checked: 2026-12-20
";

    #[test]
    fn a_price_in_euros_counts_in_dollars_only_at_the_rate_of_the_day() {
        let tool = read_tool("providers/beta/tools/company-search.yaml", IN_EUROS);
        let tool = tool.expect("a tool");
        assert_eq!(cost_of(&tool, &Rates::default()), None, "no rate, no price");
        let rates = Rates {
            day: None,
            usd: BTreeMap::from([(Currency::Eur, 1.25)]),
        };
        assert_eq!(cost_of(&tool, &rates), Some(0.625));
    }

    #[test]
    fn a_missing_price_is_never_nothing() {
        let rates = Rates::default();
        let dollar = Money {
            amount: 0.5,
            currency: Currency::Usd,
        };
        assert_eq!(in_usd(&[Some(dollar), Some(dollar)], &rates), Some(1.0));
        assert_eq!(in_usd(&[Some(dollar), None], &rates), None);
        assert_eq!(in_usd(&[], &rates), Some(0.0), "nothing to count");
    }

    #[test]
    fn words_are_compared_without_case_and_plural() {
        let mut words = Words::default();
        words.add("Find Work Emails of Companies", IN_TITLE);
        assert_eq!(words.weight(&stem("email")), Some(IN_TITLE));
        assert_eq!(words.weight(&stem("company")), Some(IN_TITLE));
        assert_eq!(words.weight("wor"), Some(IN_TITLE));
        assert_eq!(words.weight("wo"), None);
        assert_eq!(
            words.score(&asked_words("the work email")),
            Some(2 * IN_TITLE)
        );
        assert_eq!(words.score(&asked_words("work phone")), None);
    }

    #[test]
    fn a_plural_is_taken_off_with_care() {
        assert_eq!(stem("addresses"), "address");
        assert_eq!(stem("matches"), "match");
        assert_eq!(stem("class"), "class");
        assert_eq!(stem("bus"), "bus");
        assert_eq!(stem("stories"), "story");
    }
}
