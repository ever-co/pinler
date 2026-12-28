// SPDX-License-Identifier: Apache-2.0
//! What an answer to a buyer's question shows: the answer, whether it names the brand, the pages it cites and how many
//! of them are the project's.

use std::collections::BTreeSet;

use ever_pinler_core::contract::Answer;
use ever_pinler_research_provider_api::{
    Observation, Observed, Project, Recommendation, RunResult,
};
use ever_pinler_text_rules::characters::{is_letter_or_number, is_space, trim};
use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;

use crate::citations::{Citation, Relationship, Source, SourcePassages, explain_citations};
use crate::details::{Details, observation};
use crate::project::project_site_if_any;

/// How an answer was got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Method {
    /// A person pasted it.
    Import,
    /// A model was asked over its interface.
    #[default]
    ModelApi,
    /// It was shown by a search engine or an assistant.
    SearchSurface,
}

impl Method {
    const fn word(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::ModelApi => "model-api",
            Self::SearchSurface => "search-surface",
        }
    }
}

/// An answer with everything its supplier said about it.
#[derive(Debug, Clone, Default)]
pub struct Sample<'a> {
    /// The question.
    pub prompt: &'a str,
    /// Who answered.
    pub engine: &'a str,
    /// How it was got.
    pub method: Method,
    /// The answer.
    pub answer: &'a str,
    /// The name to look for. Without one it is the host of the project.
    pub brand: Option<&'a str>,
    /// The sites the project compares itself with, as a text or a list.
    pub comparison: Option<&'a Value>,
    /// The sources. Nothing means that the supplier sent no list, which is not the same as an empty one.
    pub citations: Option<Vec<Citation>>,
    /// The words the supplier tied to each source.
    pub passages: SourcePassages,
    /// Whether some of the sources or their places are missing.
    pub is_incomplete: bool,
    /// Whether the end of the answer is missing.
    pub is_truncated: bool,
    /// The model that answered, as the supplier or the person says.
    pub model: Option<&'a str>,
    /// The model that was asked for.
    pub requested_model: Option<&'a str>,
    /// The id the supplier has for the search.
    pub search_id: Option<&'a str>,
    /// When it was answered.
    pub observed_at: Option<&'a str>,
    /// For which place and in which language, see [`project_locale`] and [`unreported_locale`].
    pub locale: Details,
}

/// The place and the language of an answer that was asked for in those of the project. Either may be unknown.
#[must_use]
pub fn project_locale(market: Option<&str>, language: Option<&str>) -> Details {
    Details::new()
        .with("market", market)
        .with("language", language)
}

/// The place and the language of an answer whose supplier says neither.
#[must_use]
pub fn unreported_locale(project: &Project) -> Details {
    Details::new()
        .with("market", None::<&str>)
        .with("language", None::<&str>)
        .with("projectMarket", project.market.as_str())
        .with("projectLanguage", project.language.as_str())
        .with("requestedCountry", None::<&str>)
        .with("marketSource", "not reported")
        .with("languageSource", "not reported")
}

/// Reads an answer for the project with this domain. With an empty domain the question is asked for no project: then
/// nothing is said about pages of the project, and a mention is looked for only when the sample names a brand.
///
/// # Errors
///
/// When there is a domain and it names no host. The answer is paid for by then, so a plugin asks
/// [`project_site_if_any`] before it sends the question.
pub fn analyze_answer(domain: &str, sample: &Sample<'_>) -> Answer<RunResult> {
    let host = project_site_if_any(domain)?;
    let details = details(sample);
    let answer = Observation {
        value: Some(Observed::Text(sample.answer.to_owned())),
        ..observation("answer", sample.prompt, details.clone())
    };
    let brand = sample.brand.map(trim).filter(|brand| !brand.is_empty());
    let brand = brand.or(host.as_deref());
    let mention = brand.map(|brand| mention(sample, brand, &details));
    let given = sample.citations.as_deref().unwrap_or_default();
    let sources = explain_citations(
        sample.answer,
        host.as_deref().unwrap_or_default(),
        sample.comparison,
        given,
        &sample.passages,
    );
    let mut observations = vec![answer];
    observations.extend(mention);
    let citations = sources
        .iter()
        .map(|source| citation(source, host.is_some(), &details));
    observations.extend(citations);
    let mut recommendations = Vec::new();
    if host.is_some() {
        let cited = Cited::new(sample, given.len(), &sources);
        recommendations = cited.advice(observations.len());
        observations.push(cited.observation(details));
    }
    Ok(RunResult {
        observations,
        recommendations,
        cost: None,
    })
}

fn details(sample: &Sample<'_>) -> Details {
    let said_by = match sample.method {
        Method::Import => "import",
        Method::ModelApi | Method::SearchSurface => "provider",
    };
    let model = sample.model.filter(|model| !model.is_empty());
    let known = |value: Option<&str>| value.filter(|value| !value.is_empty()).map(str::to_owned);
    Details::new()
        .with("engine", sample.engine)
        .with("method", sample.method.word())
        .with("prompt", sample.prompt)
        .known("model", model)
        .known("modelSource", model.map(|_| said_by))
        .known("requestedModel", known(sample.requested_model))
        .known("supplierSearchId", known(sample.search_id))
        .known("truncated", sample.is_truncated.then_some(true))
        .known("observedAt", known(sample.observed_at))
        .and(sample.locale.clone())
}

/// Whether the answer names the brand. The end of an answer that was cut may have named it, so then only a yes counts.
fn mention(sample: &Sample<'_>, brand: &str, details: &Details) -> Observation {
    let value = match (names(sample.answer, brand), sample.is_truncated) {
        (true, _) => Some(1),
        (false, true) => None,
        (false, false) => Some(0),
    };
    let how = Details::new().with("match", "case-insensitive literal phrase");
    Observation {
        value: value.map(|value: u8| Observed::Number(value.into())),
        ..observation("mention", brand, details.clone().and(how))
    }
}

/// Whether the visible words of an answer hold a name as whole words, in any case and any form of its characters. The
/// address of a link is no mention. The language of the server changes nothing.
fn names(answer: &str, brand: &str) -> bool {
    let answer = plain_form(&without_addresses(&without_link_targets(answer)));
    let brand = plain_form(brand);
    let Some(first) = brand.chars().next() else {
        return false;
    };
    let mut from = 0;
    while let Some(place) = answer.get(from..).and_then(|rest| rest.find(&brand)) {
        let start = from + place;
        let before = answer
            .get(..start)
            .and_then(|before| before.chars().next_back());
        let behind = answer
            .get(start + brand.len()..)
            .and_then(|behind| behind.chars().next());
        let is_edge =
            |character: Option<char>| character.is_none_or(|one| !is_letter_or_number(one));
        if is_edge(before) && is_edge(behind) {
            return true;
        }
        from = start + first.len_utf8();
    }
    false
}

fn plain_form(text: &str) -> String {
    let normal: String = text.nfkc().collect();
    normal.to_lowercase()
}

/// Every `[words](https://…)` as its words.
fn without_link_targets(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    // Many brackets can open before one closes, so what stands behind that one is read once for all of them.
    let mut closing: Option<(usize, Option<usize>)> = None;
    while let Some(start) = rest.find('[') {
        let (before, link) = rest.split_at(start);
        plain.push_str(before);
        let behind = link.get(1..).unwrap_or_default();
        let place = text.len() - behind.len();
        if closing.is_none_or(|(end, _)| end < place) {
            closing = behind.find(']').map(|end| {
                let end = place + end;
                (end, text.get(end + 1..).and_then(target_length))
            });
        }
        let Some((end, target)) = closing else {
            plain.push_str(link);
            return plain;
        };
        if let Some(length) = target {
            plain.push_str(text.get(place..end).unwrap_or_default());
            rest = text.get(end + 1 + length..).unwrap_or_default();
        } else {
            plain.push('[');
            rest = behind;
        }
    }
    plain.push_str(rest);
    plain
}

/// The length of `(https://…)` at the start of a text.
fn target_length(text: &str) -> Option<usize> {
    let address = text.strip_prefix('(')?;
    let scheme = scheme_length(address)?;
    let behind = address.get(scheme..)?;
    let end = behind.find(|sign: char| sign == ')' || is_space(sign))?;
    behind
        .get(end..)?
        .starts_with(')')
        .then_some(end + scheme + 2)
}

/// A text without its addresses.
fn without_addresses(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(['h', 'H']) {
        let (before, address) = rest.split_at(start);
        plain.push_str(before);
        let length = scheme_length(address).and_then(|scheme| {
            let behind = address.get(scheme..)?;
            let end = behind.find(|sign: char| matches!(sign, '<' | '>') || is_space(sign));
            let end = end.unwrap_or(behind.len());
            (end > 0).then_some(scheme + end)
        });
        if length.is_none() {
            plain.extend(address.chars().next());
        }
        rest = address.get(length.unwrap_or(1)..).unwrap_or_default();
    }
    plain.push_str(rest);
    plain
}

/// The length of `http://` or `https://` at the start of a text, in any case.
fn scheme_length(text: &str) -> Option<usize> {
    let schemes = ["https://", "http://"];
    let found = schemes.iter().find(|scheme| {
        let start = text.get(..scheme.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    });
    found.map(|scheme| scheme.len())
}

/// A source. Whether it is the project's own is said only where there is a project.
fn citation(source: &Source, has_project: bool, details: &Details) -> Observation {
    let url = source.url.to_string();
    let excerpt = Some(&source.excerpt).filter(|excerpt| !excerpt.is_empty());
    let span = source.span.as_ref();
    let is_owned = source.relationship == Relationship::Project;
    let more = Details::new()
        .known("owned", has_project.then_some(is_owned))
        .with("relationship", json!(source.relationship))
        .known("matchedDomain", source.matched_domain.clone())
        .with("attachment", json!(source.attachment))
        .with("passages", json!(source.passages))
        .with("passageCount", source.passage_count)
        .known("start", span.map(|span| span.start))
        .known("end", span.map(|span| span.end));
    Observation {
        value: Some(Observed::Text(excerpt.unwrap_or(&url).clone())),
        url: Some(url.clone()),
        ..observation("citation", source.title.clone(), details.clone().and(more))
    }
}

/// The count of the project's pages among the sources.
struct Cited {
    coverage: &'static str,
    /// Different pages of the project.
    owned: usize,
    /// Sources a person can open.
    readable: usize,
    invalid: usize,
}

const NOT_SUPPLIED: &str = "not supplied";
const PARTIAL: &str = "partial";
const SUPPLIED: &str = "supplied";
/// How many citations a recommendation points at.
const POINTED_AT: usize = 6;

impl Cited {
    fn new(sample: &Sample<'_>, given: usize, sources: &[Source]) -> Self {
        let is_owned = |source: &&Source| source.relationship == Relationship::Project;
        let owned: BTreeSet<&str> = sources
            .iter()
            .filter(is_owned)
            .map(|source| source.url.as_str())
            .collect();
        let invalid = given - sources.len();
        let coverage = match (&sample.citations, invalid > 0 || sample.is_incomplete) {
            (None, _) => NOT_SUPPLIED,
            (Some(_), true) => PARTIAL,
            (Some(_), false) => SUPPLIED,
        };
        Self {
            coverage,
            owned: owned.len(),
            readable: sources.len(),
            invalid,
        }
    }

    fn observation(&self, details: Details) -> Observation {
        let is_known = self.coverage == SUPPLIED || self.owned > 0;
        let least = (self.coverage == PARTIAL).then_some("minimum observed");
        let more = Details::new()
            .with("coverage", self.coverage)
            .with("invalidSources", self.invalid)
            .known("countKind", least);
        Observation {
            value: is_known.then(|| Observed::Number(self.owned.into())),
            ..observation(
                "cited-pages",
                "Distinct project URLs cited",
                details.and(more),
            )
        }
    }

    /// What to do when every source is known and none is the project's. `place` is where the count will stand among the
    /// observations, behind the answer, the mention and the citations.
    fn advice(&self, place: usize) -> Vec<Recommendation> {
        if self.readable == 0 || self.owned > 0 || self.coverage != SUPPLIED {
            return Vec::new();
        }
        let citations = (2..place).take(POINTED_AT);
        let evidence = [0, place].into_iter().chain(citations);
        let why = "This answer cites other sources. Review the linked claims and check whether a relevant project page already answers the question.";
        vec![Recommendation {
            priority: None,
            title: "Compare the cited sources for this buyer question".to_owned(),
            reason: why.to_owned(),
            evidence: evidence.map(|place| place as u64).collect(),
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(answer: &str) -> Sample<'_> {
        Sample {
            prompt: "Which shop?",
            engine: "an-engine",
            answer,
            ..Sample::default()
        }
    }

    fn value(result: &RunResult, kind: &str) -> Value {
        let found = result.observations.iter().find(|one| one.kind == kind);
        serde_json::to_value(found.expect("the observation")).expect("JSON")["value"].clone()
    }

    #[test]
    fn a_name_counts_as_whole_words_that_a_reader_sees() {
        for (answer, brand, is_named) in [
            ("Try Shop.", "shop", true),
            ("Workshop, shopping", "Shop", false),
            ("workshop or shop", "Shop", true),
            ("\u{1f600}Shop\u{1f600}", "Shop", true),
            ("see https://shop.example.com/", "shop", false),
            ("see [our pick](https://shop.example.com/a)", "shop", false),
            ("see [Shop](https://a.example.com/)", "shop", true),
            ("see [Shop](/a) and [", "shop", true),
            ("HTTP://shop.example.com now", "now", true),
            ("the http://", "http", true),
            ("\u{ff33}\u{ff48}\u{ff4f}\u{ff50}", "shop", true),
            ("Shop+ is open", "Shop+", true),
            ("ISTANBUL", "istanbul", true),
            ("anything", "", false),
        ] {
            assert_eq!(names(answer, brand), is_named, "{answer}");
        }
    }

    #[test]
    fn a_missing_name_in_an_answer_that_was_cut_is_unknown() {
        let mut cut = sample("The best are");
        cut.is_truncated = true;
        let result = analyze_answer("example.com", &cut).expect("a result");
        assert_eq!(value(&result, "mention"), Value::Null);
        cut.answer = "The best is example.com and";
        let result = analyze_answer("example.com", &cut).expect("a result");
        assert_eq!(value(&result, "mention"), json!(1));
    }

    #[test]
    fn an_answer_for_no_project_says_nothing_about_one() {
        let mut asked = sample("See [Shop](https://shop.example.com/a).");
        asked.citations = Some(vec![Citation::of("https://shop.example.com/a")]);
        let result = analyze_answer("", &asked).expect("a result");
        let kinds: Vec<&str> = result
            .observations
            .iter()
            .map(|one| one.kind.as_str())
            .collect();
        assert_eq!(kinds, ["answer", "citation"]);
        let source = result.observations.last().expect("the source");
        assert_eq!(source.url.as_deref(), Some("https://shop.example.com/a"));
        let details = source.details.as_ref().expect("details");
        assert_eq!(details.get("owned"), None);
        assert_eq!(details["relationship"], json!("unclassified"));
        assert_eq!(result.recommendations, Vec::new());
        asked.brand = Some("Shop");
        let result = analyze_answer("", &asked).expect("a result");
        assert_eq!(value(&result, "mention"), json!(1));
        let error = analyze_answer("https://", &asked).expect_err("a refusal");
        assert_eq!(error.code, "invalid_project");
    }

    #[test]
    fn a_long_answer_full_of_brackets_is_read_in_one_go() {
        let brackets = "[".repeat(1_000_000);
        assert!(!names(&brackets, "shop"));
        let endless = format!("{brackets}](https://{}", "a".repeat(1_000_000));
        assert!(!names(&endless, "shop"));
        let addresses = "h".repeat(1_000_000);
        assert!(names(&addresses, &addresses));
    }

    #[test]
    fn missing_sources_empty_ones_and_unreadable_ones_are_told_apart() {
        let cases = [
            (None, "not supplied", Value::Null),
            (Some(vec![]), "supplied", json!(0)),
            (
                Some(vec![Citation::of("no address")]),
                "partial",
                Value::Null,
            ),
            (
                Some(vec![
                    Citation::of("no address"),
                    Citation::of("https://example.com/a"),
                ]),
                "partial",
                json!(1),
            ),
        ];
        for (citations, coverage, count) in cases {
            let mut asked = sample("Shop");
            asked.citations = citations;
            asked.locale = project_locale(None, None);
            let result = analyze_answer("example.com", &asked).expect("a result");
            let found = result.observations.last().expect("the count");
            let details = found.details.as_ref().expect("details");
            assert_eq!(details["coverage"], json!(coverage));
            assert_eq!(details["market"], Value::Null);
            assert_eq!(value(&result, "cited-pages"), count);
            assert_eq!(result.recommendations, Vec::new());
        }
    }

    #[test]
    fn sources_that_are_all_of_others_are_worth_a_look() {
        let mut asked = sample("Shop");
        let others = (0..8).map(|number| Citation::of(format!("https://other.example/{number}")));
        asked.citations = Some(others.collect());
        let result = analyze_answer("example.com", &asked).expect("a result");
        let advice = result.recommendations.first().expect("the advice");
        assert_eq!(advice.evidence, [0, 10, 2, 3, 4, 5, 6, 7]);
        assert!(result.evidence_holds());
    }

    #[test]
    fn sites_to_compare_with_come_as_a_text_or_a_list() {
        let list = json!(["other.example", 7, "https://third.example/a"]);
        let text = json!("other.example, https://third.example/a bad/site");
        for comparison in [&list, &text] {
            let mut asked = sample("Shop");
            asked.comparison = Some(comparison);
            asked.citations = Some(vec![
                Citation::of("https://www.other.example/"),
                Citation::of("https://third.example/b"),
                Citation::of("https://site.example/"),
            ]);
            let result = analyze_answer("example.com", &asked).expect("a result");
            let whose = result
                .observations
                .iter()
                .filter(|one| one.kind == "citation");
            let whose: Vec<Value> = whose
                .filter_map(|one| Some(one.details.as_ref()?["relationship"].clone()))
                .collect();
            assert_eq!(whose, ["competing", "competing", "unclassified"]);
        }
    }
}
