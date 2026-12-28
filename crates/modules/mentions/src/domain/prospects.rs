// SPDX-License-Identifier: Apache-2.0
//! Pages and sites worth asking for a mention: where they come from, what their source says of itself, and which of them
//! may be shortlisted.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::LazyLock;

use ever_pinler_host_rules::page::{imported_address, page_address, site_address};
use ever_pinler_host_rules::site::{bare_host, belongs_to_site, blocked_by};
use ever_pinler_research_data_api::{CitedPage, Observation, Observed, Run};
use ever_pinler_text_rules::characters::{is_space, trim};
use ever_pinler_visibility_api::CitingPage;
use regex::{Captures, Regex};
use serde_json::Value;
use time::{Duration, OffsetDateTime};

use super::reasons::{
    Reading, Reason, ReasonKind, add_older_reasons, merge_reasons, newer, reading_reasons,
    targeted_reasons,
};
use super::text::cut;
use crate::tables::kinds::{PageState, ProspectState};

/// The operation that finds the sites which link to a competitor and not to the product.
pub(crate) const LINK_GAP: &str = "link-gap";
/// The operation that reads the results of a search.
pub(crate) const RANK: &str = "rank";

/// The most pages one search looks at.
const MOST_CANDIDATES: usize = 1_000;
/// How long a reading says something about a page.
const READING_FRESH: Duration = Duration::days(30);
/// The longest title that is kept, in the units the old app counted.
const LONGEST_TITLE: usize = 300;

/// The spaces of the old patterns.
const SPACE: &str = r"[\s\x{FEFF}&&[^\x{85}]]";

static LIST_TITLE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let words = r"(?i-u:best|alternatives?|vs|versus|compared|comparisons?|reviews?)";
    let top = format!(r"(?i-u:top){SPACE}+[0-9]+");
    let best = format!(r"[0-9]+{SPACE}+(?i-u:best)");
    Regex::new(&format!(r"(?-u:\b)(?:{words}|{top}|{best})(?-u:\b)")).ok()
});
static TITLE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let title = r"(?s)<(?i-u:title)(?-u:\b)[^>]*>(.*?)</(?i-u:title)";
    Regex::new(&format!("{title}{SPACE}*>")).ok()
});
static ENTITY: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new("&(amp|lt|gt|quot|#39|apos|nbsp);").ok());
static LANGUAGE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let start = r"<(?i-u:html)(?-u:\b)[^>]*?(?-u:\b)(?i-u:lang)";
    let code = r"((?i-u:[a-z]{2,3}))(?:[-_][A-Za-z0-9]+)*";
    let end = r#"(?:["'>]|[\s\x{FEFF}&&[^\x{85}]])"#;
    Regex::new(&format!(r#"{start}{SPACE}*={SPACE}*["']?{code}{end}"#)).ok()
});

/// Whether a title reads as a ranking, a comparison or a list of alternatives, where one more product fits.
pub(crate) fn reads_as_list(title: &str) -> bool {
    LIST_TITLE.as_ref().is_some_and(|list| list.is_match(title))
}

/// The title of a page, from its source.
pub(crate) fn page_title(source: &str) -> Option<String> {
    let written = TITLE.as_ref()?.captures(source)?.get(1)?.as_str();
    let decoded = ENTITY
        .as_ref()?
        .replace_all(written, |entity: &Captures<'_>| {
            match entity.get(1).map_or("", |name| name.as_str()) {
                "amp" => "&",
                "lt" => "<",
                "gt" => ">",
                "quot" => "\"",
                "nbsp" => " ",
                _ => "'",
            }
        });
    let words = decoded.split(is_space).filter(|word| !word.is_empty());
    let title = words.collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return None;
    }
    Some(cut(&title, LONGEST_TITLE).to_owned())
}

/// The language a page declares, as its two or three letters.
pub(crate) fn page_language(source: &str) -> Option<String> {
    let code = LANGUAGE.as_ref()?.captures(source)?.get(1)?;
    Some(code.as_str().to_ascii_lowercase())
}

/// A page or site that may become a prospect, or bring something new to one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) address: String,
    pub(crate) host: String,
    pub(crate) title: Option<String>,
    pub(crate) reasons: Vec<Reason>,
    pub(crate) reading: Option<Reading>,
}

/// What is known of a prospect that a candidate can change.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Known {
    pub(crate) reasons: Vec<Reason>,
    pub(crate) reading: Option<Reading>,
    pub(crate) title: Option<String>,
}

impl Known {
    /// A new prospect from its first candidate.
    pub(crate) fn first(candidate: Candidate) -> Self {
        Self {
            reasons: reading_reasons(candidate.reasons, candidate.reading.as_ref()),
            reading: candidate.reading,
            title: candidate.title,
        }
    }

    /// This prospect with what a candidate brings. It is equal to this one when the candidate brings nothing.
    pub(crate) fn with(&self, candidate: &Candidate) -> Self {
        let reading = newer(self.reading.clone(), candidate.reading.clone());
        let reasons = merge_reasons(&self.reasons, &candidate.reasons);
        Self {
            reasons: reading_reasons(reasons, reading.as_ref()),
            reading,
            title: self.title.clone().or_else(|| candidate.title.clone()),
        }
    }
}

impl Candidate {
    /// Takes in the same page as an older source found it.
    pub(crate) fn add_older(&mut self, older: Self) {
        let kept = std::mem::take(&mut self.reasons);
        self.reasons = add_older_reasons(kept, &older.reasons);
        self.title = self.title.take().or(older.title);
        self.reading = newer(self.reading.take(), older.reading);
    }
}

/// A count with its word, such as "1 link" or "3 links".
pub(crate) fn count_of(count: impl fmt::Display, one: &str, many: &str) -> String {
    let count = count.to_string();
    let word = if count == "1" { one } else { many };
    format!("{count} {word}")
}

/// The number of a finding as the old app wrote it: `3` for 3.0.
fn number_of(finding: &Observation) -> Option<String> {
    let Some(Observed::Number(number)) = &finding.value else {
        return None;
    };
    Some(ever_pinler_stable_json::canonical(&Value::Number(
        number.clone(),
    )))
}

/// Answers label a source without a title with its site, which is no title at all.
pub(crate) fn answer_title(title: Option<&str>, host: &str) -> Option<String> {
    let title = title.filter(|title| !title.is_empty() && bare_host(title) != host);
    title.map(str::to_owned)
}

pub(crate) fn link_gap_detail(finding: &Observation, competitor: Option<&str>) -> String {
    let linked = format!("Links to {}", competitor.unwrap_or("a competitor"));
    match number_of(finding) {
        None => format!("{linked}, not to you"),
        Some(links) => format!(
            "{linked} ({}), not to you",
            count_of(links, "link", "links")
        ),
    }
}

/// A search result says where the page ranks, never whether it names the product: only a reading says that.
pub(crate) fn ranking_detail(finding: &Observation, keyword: Option<&str>) -> String {
    let place = number_of(finding);
    let mut parts = vec!["Ranks".to_owned()];
    parts.extend(place);
    parts.extend(keyword.map(|keyword| format!("for \"{keyword}\"")));
    if parts.len() == 1 {
        parts.push("in the search results".to_owned());
    }
    parts.join(" ")
}

/// A text value without the spaces around it, or nothing.
fn text(value: Option<&Value>) -> Option<String> {
    let text = trim(value?.as_str()?);
    (!text.is_empty()).then(|| text.to_owned())
}

/// A page answers cited, with what a reading of it found.
pub(crate) fn cited_candidate(page: &CitedPage, reading: Option<Reading>) -> Option<Candidate> {
    let found = page_address(&page.url)?;
    let questions = count_of(page.question_count, "buyer question", "buyer questions");
    let reason = Reason {
        kind: ReasonKind::Cited,
        detail: format!("Answers cite it for {questions}"),
        run_id: Some(page.run.uuid().to_string()),
        observation: Some(page.observation),
        subject: None,
    };
    // A cited `http` page was never read, so its reading says nothing about the `https` address the prospect keeps.
    let is_read_as_cited = page.url.starts_with("https:");
    Some(Candidate {
        title: answer_title(page.title.as_deref(), &found.host),
        address: found.address,
        host: found.host,
        reasons: vec![reason],
        reading: reading.filter(|_| is_read_as_cited),
    })
}

/// The most characters of a passage a reason holds, and of a prompt.
const PASSAGE: usize = 200;
const PROMPT: usize = 110;

/// A page that answers cite while they name a competitor and leave the product out, with the question and the passage.
pub(crate) fn beside_candidate(page: &CitingPage) -> Option<Candidate> {
    let found = page_address(&page.url)?;
    let prompt = shortened(&page.prompt, PROMPT);
    let passage = shortened(&page.passage, PASSAGE);
    let detail = if passage.is_empty() {
        format!("Cited for \"{prompt}\", in an answer that names a competitor and not you")
    } else {
        format!("Cited for \"{prompt}\", where the answer says: \"{passage}\"")
    };
    Some(Candidate {
        address: found.address,
        host: found.host,
        title: None,
        reasons: vec![Reason {
            kind: ReasonKind::Cited,
            detail,
            run_id: None,
            observation: None,
            subject: None,
        }],
        reading: None,
    })
}

/// The words on one line up to so many characters, cut after a whole word.
fn shortened(words: &str, most: usize) -> String {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some((end, _)) = words.char_indices().nth(most) else {
        return words;
    };
    let kept = &words[..end];
    let kept = kept.rsplit_once(' ').map_or(kept, |(whole, _)| whole);
    format!("{kept}…")
}

/// The sites and pages a completed run found.
pub(crate) fn run_candidates(run: &Run) -> Vec<Candidate> {
    let findings = (0..).zip(&run.observations);
    match run.capability.as_str() {
        LINK_GAP => findings
            .filter_map(|(index, finding)| linking_site(run, index, finding))
            .collect(),
        RANK => {
            let keyword = text(run.input.get("keyword"));
            findings
                .filter_map(|(index, finding)| ranked_list(run, keyword.as_ref(), index, finding))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// A site that links to a competitor and not to the product.
fn linking_site(run: &Run, index: u32, finding: &Observation) -> Option<Candidate> {
    if finding.kind != "link-gap" {
        return None;
    }
    let found = imported_address(&finding.label)?;
    let details = finding.details.as_ref();
    let competitor = text(details.and_then(|details| details.get("competitor")));
    let reason = Reason {
        kind: ReasonKind::LinkGap,
        detail: link_gap_detail(finding, competitor.as_deref()),
        run_id: Some(run.id.uuid().to_string()),
        observation: Some(index),
        subject: Some(competitor),
    };
    Some(Candidate {
        address: site_address(&found.host),
        host: found.host,
        title: None,
        reasons: vec![reason],
        reading: None,
    })
}

/// A page among the results of a search whose title reads as a list.
fn ranked_list(
    run: &Run,
    keyword: Option<&String>,
    index: u32,
    finding: &Observation,
) -> Option<Candidate> {
    if finding.kind != "organic-result" || !reads_as_list(&finding.label) {
        return None;
    }
    let found = page_address(finding.url.as_deref().unwrap_or_default())?;
    let reason = Reason {
        kind: ReasonKind::RankingList,
        detail: ranking_detail(finding, keyword.map(String::as_str)),
        run_id: Some(run.id.uuid().to_string()),
        observation: Some(index),
        subject: Some(keyword.cloned()),
    };
    Some(Candidate {
        address: found.address,
        host: found.host,
        title: Some(finding.label.clone()),
        reasons: vec![reason],
        reading: None,
    })
}

/// The sites of the product and of the competitors it saved. Nobody pitches them for a mention.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub(crate) struct ExcludedSites {
    pub(crate) own: Vec<String>,
    pub(crate) competitors: Vec<String>,
}

/// Why a site is never a prospect.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct SiteRefusal {
    pub(crate) reason: String,
    pub(crate) blocked: bool,
}

/// Why this site is never a prospect: somebody blocked it, it is the product's own, or a saved competitor's.
pub(crate) fn site_refusal(
    host: &str,
    blocked: &[String],
    excluded: &ExcludedSites,
) -> Option<SiteRefusal> {
    if let Some(site) = blocked_by(host, blocked) {
        return Some(SiteRefusal {
            reason: format!("You blocked {site}."),
            blocked: true,
        });
    }
    let is_among = |sites: &[String]| sites.iter().any(|site| belongs_to_site(host, site));
    let reason = if is_among(&excluded.own) {
        "Your own site."
    } else if is_among(&excluded.competitors) {
        "A saved competitor's site."
    } else {
        return None;
    };
    Some(SiteRefusal {
        reason: reason.to_owned(),
        blocked: false,
    })
}

/// What a person is told who shortlists or reopens a prospect on such a site.
pub(crate) fn refused_move(refusal: &SiteRefusal, state: ProspectState) -> String {
    let next = match (refusal.blocked, state) {
        (true, _) => "Unblock it first.",
        (false, ProspectState::Skipped) => "Leave it skipped.",
        (false, _) => "Skip it instead.",
    };
    format!("{} {next}", refusal.reason)
}

/// What keeps a page off the shortlist. It gets there only from a recent reading that found it live, in a targeted
/// language and without a link to the product: anything else would be a pitch about a page that is gone or already done.
pub(crate) fn shortlist_problem(
    reading: Option<&Reading>,
    languages: &[String],
    now: OffsetDateTime,
) -> Option<String> {
    let say = |sentence: &str| Some(sentence.to_owned());
    let Some(reading) = reading else {
        return say("Read the page first, so Pinler knows it is live and does not link you yet.");
    };
    if now - reading.checked_at > READING_FRESH {
        return say("Read the page again: the last reading is more than 30 days old.");
    }
    match reading.state {
        PageState::Gone => {
            return say("The page is gone, so there is nothing to ask about. Skip it instead.");
        }
        PageState::Unreadable => {
            return say(
                "Pinler could not read the page. Open it yourself, then read it again or skip it.",
            );
        }
        PageState::Found => {}
    }
    if reading.links_product {
        return say("The page already links to your product. Skip it instead.");
    }
    if languages.is_empty() {
        return None;
    }
    let Some(language) = &reading.language else {
        return say(
            "Pinler does not know this page's language. Read the page; if it still names none, your targeting cannot keep it.",
        );
    };
    if languages.contains(language) {
        return None;
    }
    Some(format!(
        "The page is in {language}, a language your targeting leaves out."
    ))
}

/// The candidates of a search, each page once, without the sites that are never prospects and the reasons that do not
/// count. The sources come newest first, so an older one adds only what the page does not have yet.
pub(crate) fn gather(
    found: impl IntoIterator<Item = Candidate>,
    left_out: &[ReasonKind],
    blocked: &[String],
    excluded: &ExcludedSites,
) -> Vec<Candidate> {
    let mut gathered: Vec<Candidate> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    for mut candidate in found {
        if site_refusal(&candidate.host, blocked, excluded).is_some() {
            continue;
        }
        candidate.reasons = targeted_reasons(candidate.reasons, left_out);
        if candidate.reasons.is_empty() {
            continue;
        }
        if let Some(place) = places.get(&candidate.address) {
            gathered[*place].add_older(candidate);
            continue;
        }
        if gathered.len() < MOST_CANDIDATES {
            places.insert(candidate.address.clone(), gathered.len());
            gathered.push(candidate);
        }
    }
    gathered
}

/// A line somebody pasted that names no prospect, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RefusedLine {
    pub(crate) line: String,
    pub(crate) reason: String,
}

/// The candidates of pasted lines, and the lines that name none.
pub(crate) fn imported(
    lines: Vec<String>,
    note: Option<&str>,
    blocked: &[String],
    excluded: &ExcludedSites,
) -> (Vec<Candidate>, Vec<RefusedLine>) {
    let note = note.map(trim).filter(|note| !note.is_empty());
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut known: HashSet<String> = HashSet::new();
    let mut refused = Vec::new();
    for line in lines {
        let Some(found) = imported_address(&line) else {
            let reason = "Not a web address.".to_owned();
            refused.push(RefusedLine { line, reason });
            continue;
        };
        if let Some(refusal) = site_refusal(&found.host, blocked, excluded) {
            let reason = refusal.reason;
            refused.push(RefusedLine { line, reason });
            continue;
        }
        if !known.insert(found.address.clone()) {
            continue;
        }
        candidates.push(Candidate {
            address: found.address,
            host: found.host,
            title: None,
            reasons: vec![Reason {
                kind: ReasonKind::Imported,
                detail: note.unwrap_or("Added by hand").to_owned(),
                run_id: None,
                observation: None,
                subject: None,
            }],
            reading: None,
        });
    }
    (candidates, refused)
}
