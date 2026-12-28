// SPDX-License-Identifier: Apache-2.0
//! What the supplier found out about keywords, domains and links.
//!
//! The question names a site, a place and a language, and the answer repeats them. An answer to another question, one
//! with a count that is not the count of its rows, or a row without a name is refused as a whole: half a result would
//! be read as a whole one.

use std::collections::BTreeMap;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_research_provider_api::{Observation, Observed, Recommendation, RunResult};
use ever_pinler_supplier_evidence::values::{list, number, object, text};
use ever_pinler_supplier_evidence::{Details, observation, safe_link};
use ever_pinler_text_rules::characters::trim;
use serde_json::{Number, Value, json};

use super::Operation;
use super::numbers::{count, is_same};
use super::order::organic_figures;
use crate::wire::{NO_ROWS, Reply, Row, code_of};

const INCONSISTENT: &str =
    "The supplier returned an incomplete or inconsistent commercial research result.";
/// The rank of a domain on the scale the supplier uses when the question names none.
const LARGEST_RANK: f64 = 1_000.0;
/// How many findings a recommendation points at.
const POINTED_AT: usize = 5;

const LINK_COUNTS: [&str; 4] = [
    "backlinks",
    "referring_domains",
    "referring_main_domains",
    "broken_backlinks",
];

/// Reads an answer about keywords, domains or links to the question `asked`.
pub(super) fn findings(operation: Operation, asked: &Row, reply: &Reply) -> Answer<RunResult> {
    let found = found(&reply.task)?;
    let data = found.unwrap_or_else(|| object(None));
    answers_the_question(asked, data)?;
    let about = About::new(operation, asked, &reply.task, data)?;
    let (mut observations, returned) = match found {
        None => (Vec::new(), 0),
        Some(data) if operation == Operation::Backlinks => (about.link_counts(data)?, 1),
        Some(data) => {
            let items = items(data)?;
            (about.rows(operation, &items, reply)?, items.len())
        }
    };
    let recommendations = advice(operation, observations.len());
    let matching = match found {
        None => Some(Number::from(0)),
        Some(data) => count(data.get("total_count")),
    };
    let is_summary = operation == Operation::Backlinks;
    let receipt = about
        .source
        .with("request", asked.clone())
        .with("status", number(reply.task.get("status_code")))
        .with("returnedRows", returned)
        .with(
            "rowUnit",
            if is_summary {
                "summaries"
            } else {
                "result-rows"
            },
        )
        .with("totalMatchingRows", matching);
    observations.push(Observation {
        value: Some(Observed::Number(1.into())),
        ..observation("collection-receipt", "Supplier requests", receipt)
    });
    Ok(RunResult {
        observations,
        recommendations,
        cost: None,
    })
}

fn inconsistent() -> CallError {
    CallError::permanent("inconsistent_answer", INCONSISTENT)
}

/// The one result of a task, or nothing when the supplier has no rows.
fn found(task: &Row) -> Answer<Option<&Row>> {
    let result = task.get("result");
    if code_of(task.get("status_code")) == Some(NO_ROWS) {
        let is_empty = matches!(result, None | Some(Value::Null))
            || list(result).is_some_and(<[Value]>::is_empty);
        return is_empty.then_some(None).ok_or_else(inconsistent);
    }
    match list(result) {
        Some([Value::Object(one)]) => Ok(Some(one)),
        _ => Err(inconsistent()),
    }
}

/// The rows, as many as the supplier says there are.
fn items(data: &Row) -> Answer<Vec<&Row>> {
    let said = data.get("items_count").filter(|said| !said.is_null());
    let counted = said.map(|said| count(Some(said)).ok_or_else(inconsistent));
    let counted = counted.transpose()?.and_then(|counted| counted.as_u64());
    let written = data.get("items");
    if written == Some(&Value::Null) && counted == Some(0) {
        return Ok(Vec::new());
    }
    let written = list(written).ok_or_else(inconsistent)?;
    let items: Option<Vec<&Row>> = written.iter().map(Value::as_object).collect();
    let items = items.ok_or_else(inconsistent)?;
    let is_whole = counted.is_none_or(|counted| counted == items.len() as u64);
    is_whole.then_some(items).ok_or_else(inconsistent)
}

/// Refuses an answer that names another site, place or language than the question.
fn answers_the_question(asked: &Row, data: &Row) -> Answer<()> {
    let is_repeated = |name: &&str| {
        let said = data.get(*name).filter(|said| !said.is_null());
        let both = asked.get(*name).zip(said);
        both.is_none_or(|(asked, said)| is_same(asked, said))
    };
    let members = [
        "target",
        "target1",
        "target2",
        "language_code",
        "location_code",
    ];
    let targets = data.get("targets").filter(|targets| !targets.is_null());
    let same_targets = asked
        .get("targets")
        .zip(targets)
        .is_none_or(|(asked, said)| {
            let (asked, said) = (object(Some(asked)), object(Some(said)));
            asked == said
        });
    let is_answer = members.iter().all(is_repeated) && same_targets;
    is_answer.then_some(()).ok_or_else(inconsistent)
}

fn counted(value: Option<&Value>) -> Option<Observed> {
    count(value).map(Observed::Number)
}

/// The name of a finding. A row without one cannot be shown.
fn label(value: Option<&Value>) -> Answer<&str> {
    let label = trim(text(value));
    (!label.is_empty())
        .then_some(label)
        .ok_or_else(inconsistent)
}

/// A text the supplier did not leave empty.
fn said(value: Option<&Value>) -> Option<&str> {
    Some(text(value)).filter(|said| !said.is_empty())
}

fn link(value: Option<&Value>) -> Option<String> {
    safe_link(value).map(String::from)
}

/// What every finding of one answer has in common.
struct About<'a> {
    asked: &'a Row,
    source: Details,
    location: Option<Number>,
    language: Option<&'a str>,
}

impl<'a> About<'a> {
    fn new(operation: Operation, asked: &'a Row, task: &Row, data: &'a Row) -> Answer<Self> {
        let source = Details::new().with("taskId", label(task.get("id"))?);
        let location = number(data.get("location_code"));
        let language = said(data.get("language_code"));
        let is_about_links = matches!(
            operation,
            Operation::Backlinks | Operation::Links | Operation::LinkGap
        );
        let source = if is_about_links {
            source.with("scope", "backlink-index")
        } else {
            source
                .with("scope", "google-search-market")
                .with("location", location.clone())
                .with("language", language)
        };
        Ok(Self {
            asked,
            source,
            location,
            language,
        })
    }

    fn asked(&self, name: &str) -> Value {
        self.asked.get(name).cloned().unwrap_or_default()
    }

    /// The source with the place and the language of one row, where the row has its own.
    fn source_of(&self, row: &Row) -> Details {
        let location = number(row.get("location_code")).or_else(|| self.location.clone());
        let language = said(row.get("language_code")).or(self.language);
        self.source
            .clone()
            .with("location", location)
            .with("language", language)
    }

    fn rows(
        &self,
        operation: Operation,
        items: &[&Row],
        reply: &Reply,
    ) -> Answer<Vec<Observation>> {
        if operation == Operation::Domain {
            return self.figures(items, &organic_figures(&reply.body));
        }
        let read = |item: &&Row| match operation {
            Operation::KeywordGap => self.uncovered(item),
            Operation::Competitors => self.competitor(item),
            Operation::Links => self.link(item),
            Operation::LinkGap => self.referring_site(item),
            _ => self.keyword(item),
        };
        items.iter().map(read).collect()
    }

    fn keyword(&self, term: &Row) -> Answer<Observation> {
        let info = object(term.get("keyword_info"));
        let properties = object(term.get("keyword_properties"));
        let intent = object(term.get("search_intent_info"));
        let details = self
            .source_of(term)
            .with("unit", "estimated-searches-per-month")
            .with("cpc", number(info.get("cpc")))
            .with("cpcUnit", "USD-per-click")
            .with("difficulty", number(properties.get("keyword_difficulty")))
            .with("difficultyScale", json!([0, 100]))
            .with("intent", said(intent.get("main_intent")))
            .with("metricsUpdatedAt", said(info.get("last_updated_time")));
        Ok(Observation {
            value: counted(info.get("search_volume")),
            ..observation("keyword", label(term.get("keyword"))?, details)
        })
    }

    /// A query where the other site stands and the project does not.
    fn uncovered(&self, item: &Row) -> Answer<Observation> {
        let first = object(item.get("first_domain_serp_element"));
        let second = item.get("second_domain_serp_element");
        let is_covered = second.is_some_and(|second| !second.is_null());
        if text(first.get("type")) != "organic" || is_covered {
            return Err(inconsistent());
        }
        let found = self.keyword(object(item.get("keyword_data")))?;
        let mut details = found.details.unwrap_or_default();
        let more = [
            ("competitor", self.asked("target1")),
            ("excludedTarget", self.asked("target2")),
            ("position", count(first.get("rank_group")).into()),
            ("absolutePosition", count(first.get("rank_absolute")).into()),
        ];
        details.extend(more.map(|(name, value)| (name.to_owned(), value)));
        Ok(Observation {
            kind: "keyword-gap".to_owned(),
            url: link(first.get("url")),
            details: Some(details),
            ..found
        })
    }

    fn competitor(&self, item: &Row) -> Answer<Observation> {
        let source = self.source.clone();
        let details = source
            .with("target", self.asked("target"))
            .with("unit", "shared-organic-keywords")
            .with("averagePosition", number(item.get("avg_position")))
            .with("averagePositionScope", "intersecting-keywords");
        Ok(Observation {
            value: counted(item.get("intersections")),
            ..observation("competitor", label(item.get("domain"))?, details)
        })
    }

    fn link(&self, item: &Row) -> Answer<Observation> {
        let from = item.get("url_from");
        let site = item
            .get("domain_from")
            .filter(|site| !text(Some(site)).is_empty());
        let source = self.source.clone();
        let details = source
            .known("target", link(item.get("url_to")))
            .known("firstSeen", item.get("first_seen").cloned())
            .known("lastSeen", item.get("last_seen").cloned())
            .known("dofollow", item.get("dofollow").cloned())
            .known("linkType", item.get("item_type").cloned());
        let anchor = said(item.get("anchor")).map(str::to_owned);
        Ok(Observation {
            value: anchor.map(Observed::Text),
            url: link(from),
            ..observation("backlink", label(site.or(from))?, details)
        })
    }

    /// A site that links to the other site and not to the project.
    fn referring_site(&self, item: &Row) -> Answer<Observation> {
        let found = object(object(item.get("domain_intersection")).get("1"));
        let competitor = object(self.asked.get("targets")).get("1").cloned();
        let source = self.source.clone();
        let details = source
            .with("competitor", competitor)
            .with("excludedTargets", self.asked("exclude_targets"))
            .with("unit", "backlinks")
            .known("firstSeen", found.get("first_seen").cloned());
        Ok(Observation {
            value: counted(found.get("backlinks")),
            ..observation("link-gap", label(found.get("target"))?, details)
        })
    }

    /// The figures of a domain in ordinary search results, in the order the supplier wrote them.
    fn figures(&self, items: &[&Row], orders: &[Vec<String>]) -> Answer<Vec<Observation>> {
        let mut found = Vec::new();
        for (place, item) in items.iter().enumerate() {
            let organic = object(item.get("metrics")).get("organic");
            let organic = object(Some(organic.ok_or_else(inconsistent)?));
            let order = orders.get(place).map_or_default(Vec::as_slice);
            let places = order
                .iter()
                .enumerate()
                .rev()
                .map(|(place, name)| (name, place));
            let places: BTreeMap<&String, usize> = places.collect();
            let mut figures: Vec<(&String, &Value)> = organic.iter().collect();
            figures.sort_by_key(|(name, _)| places.get(name));
            let source = self.source_of(item).with("target", self.asked("target"));
            found.extend(figures.into_iter().filter_map(|one| figure(one, &source)));
        }
        Ok(found)
    }

    fn link_counts(&self, data: &Row) -> Answer<Vec<Observation>> {
        if !LINK_COUNTS.iter().any(|name| data.contains_key(*name)) {
            return Err(inconsistent());
        }
        let about = |metric: &str, unit: &str| {
            let source = self.source.clone().with("target", self.asked("target"));
            source.with("metric", metric).with("unit", unit)
        };
        let mut found: Vec<Observation> = LINK_COUNTS
            .iter()
            .map(|name| {
                let is_of_sites = name.contains("domains");
                let unit = if is_of_sites { "domains" } else { "backlinks" };
                let details = about(name, unit);
                Observation {
                    value: counted(data.get(*name)),
                    ..observation("link-metric", name.replace('_', " "), details)
                }
            })
            .collect();
        let rank = number(data.get("rank"));
        let is_on_scale = |rank: &Number| {
            rank.as_f64()
                .is_some_and(|rank| (0.0..=LARGEST_RANK).contains(&rank))
        };
        let details = about("rank", "score").with("scale", json!([0, 1000]));
        found.push(Observation {
            value: rank.filter(is_on_scale).map(Observed::Number),
            ..observation("link-metric", "domain rank", details)
        });
        Ok(found)
    }
}

/// A figure of a domain. One whose unit is not known is shown when it is a number.
fn figure((name, value): (&String, &Value), source: &Details) -> Option<Observation> {
    let unit = unit_of(name);
    if unit.is_none() && !value.is_number() {
        return None;
    }
    let details = source.clone().with("unit", unit);
    Some(Observation {
        value: number(Some(value)).map(Observed::Number),
        ..observation("domain-metric", name.clone(), details)
    })
}

fn unit_of(figure: &str) -> Option<&'static str> {
    match figure {
        "etv" => Some("estimated-visits-per-month"),
        "estimated_paid_traffic_cost" => Some("estimated-USD-per-month"),
        "count" | "is_new" | "is_up" | "is_down" | "is_lost" => Some("keywords"),
        _ => is_position(figure).then_some("keywords"),
    }
}

/// `pos_1` or `pos_2_3`: how many keywords stand there.
fn is_position(figure: &str) -> bool {
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|sign| sign.is_ascii_digit());
    figure.strip_prefix("pos_").is_some_and(|places| {
        let (first, last) = places.split_once('_').unwrap_or((places, "0"));
        is_number(first) && is_number(last)
    })
}

/// What to do about the gaps, with the first of them as its reason.
fn advice(operation: Operation, found: usize) -> Vec<Recommendation> {
    let title = match operation {
        Operation::KeywordGap => "Investigate the leading uncovered queries",
        Operation::LinkGap => "Review relevant referring domains",
        _ => return Vec::new(),
    };
    if found == 0 {
        return Vec::new();
    }
    let why = "The supplier found these opportunities in the competing domain profile. Evaluate their relevance to your audience.";
    vec![Recommendation {
        priority: None,
        title: title.to_owned(),
        reason: why.to_owned(),
        evidence: (0..found.min(POINTED_AT) as u64).collect(),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_of_a_domain_is_known_by_its_name() {
        for name in [
            "pos_1",
            "pos_2_3",
            "pos_91_100",
            "count",
            "is_up",
            "is_lost",
        ] {
            assert_eq!(unit_of(name), Some("keywords"), "{name}");
        }
        for name in [
            "pos_",
            "pos_1_",
            "pos__2",
            "pos_1_2_3",
            "pos_a",
            "is_other",
            "counts",
            "",
        ] {
            assert_eq!(unit_of(name), None, "{name}");
        }
        assert_eq!(unit_of("etv"), Some("estimated-visits-per-month"));
    }
}
