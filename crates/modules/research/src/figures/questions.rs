// SPDX-License-Identifier: Apache-2.0
//! What the answer to a question says of its sources, one [`Bucket`] for each answer, and the pages it cites.
//!
//! The bucket is told from the whole run: the one count of own pages, and whose the links are. What cannot be tied to
//! one answer is said to be so and never guessed.

use std::fmt::Write as _;

use ever_pinler_research_data_api::Bucket;
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use url::Url;

use super::answers::belongs;
use super::written::{is_text, text_of, trimmed};

/// The name of a bucket, as the reports write it and a row keeps it.
pub(crate) const fn name_of(bucket: Bucket) -> &'static str {
    match bucket {
        Bucket::CompetingNoOwned => "competing-no-owned",
        Bucket::OwnedCited => "owned-cited",
        Bucket::OtherSources => "other-sources",
        Bucket::EmptyList => "empty-list",
        Bucket::PartialList => "partial-list",
        Bucket::MissingList => "missing-list",
        Bucket::Unattributed => "unattributed",
        Bucket::NoAnswer => "no-answer",
    }
}

/// The bucket with a name a row keeps.
pub(crate) fn bucket_named(name: &str) -> Option<Bucket> {
    let mut all = Bucket::ALL.into_iter();
    all.find(|bucket| name_of(*bucket) == name)
}

/// Where an answer to a question falls, and what shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sources {
    pub(crate) bucket: Bucket,
    /// The place of the count of own pages, when that one finding belongs to this answer alone.
    pub(crate) coverage: Option<i32>,
    /// The place and the host of the first link of a competitor, when that is what the bucket says.
    pub(crate) competing: Option<(i32, String)>,
    /// The pages the answer cited, when the bucket tells of its links.
    pub(crate) citations: Vec<Citation>,
}

/// A page an answer cited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Citation {
    /// The place of the link among the findings of the run.
    pub(crate) position: i32,
    /// The address without the part after `#`, which only scrolls the page.
    pub(crate) page: String,
    /// The SHA-256 of that address, by which the page is asked for.
    pub(crate) page_key: String,
    pub(crate) title: Option<String>,
    /// Its host in lower case, without `www.`.
    pub(crate) site: String,
    /// Whose the supplier says it is, such as `project` or `competing`.
    pub(crate) relationship: Option<String>,
    /// The site of the competitor the supplier matched it with.
    pub(crate) matched: Option<String>,
}

/// A link of a run, as far as the bucket asks about it.
struct Link {
    position: i32,
    /// Its host, or nothing for an address that names none in plain letters.
    host: Option<String>,
    is_own: bool,
    is_competing: bool,
}

/// The answer a run is asked about.
#[derive(Debug, Clone, Copy)]
pub(super) struct Asked<'a> {
    pub(super) details: &'a Value,
    pub(super) returned: bool,
    /// How many answers the run holds.
    pub(super) of: usize,
}

fn place(position: usize) -> i32 {
    i32::try_from(position).unwrap_or(i32::MAX)
}

fn stated(finding: &Value, name: &str) -> Option<String> {
    let value = finding.get("details")?.get(name);
    text_of(value).map(std::borrow::Cow::into_owned)
}

/// What a run says of the sources of one of its answers, for a project on this domain.
pub(super) fn sources_of(findings: &[Value], domain: &str, answer: Asked<'_>) -> Sources {
    let of_kind = |kind: &'static str| {
        let placed = findings.iter().enumerate();
        placed.filter(move |(_, finding)| is_text(finding.get("kind"), kind))
    };
    let counts: Vec<(usize, &Value)> = of_kind("cited-pages").collect();
    let links: Vec<Link> = of_kind("citation")
        .map(|(position, finding)| link(position, finding, domain))
        .collect();
    let mut related = of_kind("cited-pages").chain(of_kind("citation"));
    let is_mixed = related.any(|(_, finding)| !belongs(finding, answer.details));
    let is_alone = answer.of == 1 && counts.len() < 2 && !is_mixed;
    let count = counts.first().map(|(_, count)| *count);
    let bucket = bucket_of(answer.returned, is_alone, count, &links);
    let competing = links.iter().find(|link| link.is_competing);
    let competing = competing.filter(|_| bucket == Bucket::CompetingNoOwned);
    let citing = Bucket::CITING.contains(&bucket);
    let cited = of_kind("citation").filter(|_| citing);
    Sources {
        bucket,
        coverage: counts
            .first()
            .filter(|_| is_alone)
            .map(|(position, _)| place(*position)),
        competing: competing.and_then(|link| Some((link.position, link.host.clone()?))),
        citations: cited
            .filter_map(|(position, finding)| citation(position, finding))
            .collect(),
    }
}

fn bucket_of(returned: bool, is_alone: bool, count: Option<&Value>, links: &[Link]) -> Bucket {
    if !returned {
        return Bucket::NoAnswer;
    }
    if !is_alone {
        return Bucket::Unattributed;
    }
    let coverage = count.and_then(|count| stated(count, "coverage"));
    match coverage.as_deref() {
        Some("partial") => Bucket::PartialList,
        Some("supplied") => bucket_of_whole_list(count, links),
        _ => Bucket::MissingList,
    }
}

/// The bucket of an answer whose list of sources is complete. A count and a list that say two things of the own pages
/// are not believed.
fn bucket_of_whole_list(count: Option<&Value>, links: &[Link]) -> Bucket {
    let amount = count.and_then(|count| count.get("value")?.as_f64());
    let Some(amount) = amount.filter(|amount| *amount >= 0.0) else {
        return Bucket::Unattributed;
    };
    let is_unread = links.iter().any(|link| link.host.is_none());
    let cites_own = links.iter().any(|link| link.is_own);
    if is_unread || cites_own != (amount > 0.0) {
        return Bucket::Unattributed;
    }
    if cites_own {
        return Bucket::OwnedCited;
    }
    if links.is_empty() {
        return Bucket::EmptyList;
    }
    if links.iter().any(|link| link.is_competing) {
        return Bucket::CompetingNoOwned;
    }
    Bucket::OtherSources
}

fn link(position: usize, finding: &Value, domain: &str) -> Link {
    let host = finding
        .get("url")
        .and_then(Value::as_str)
        .and_then(plain_host);
    let owned = stated(finding, "owned");
    let relationship = stated(finding, "relationship");
    let stands_on = |site: &str| host.as_deref().is_some_and(|host| is_on(host, site));
    let is_marked = owned.as_deref() == Some("true") || relationship.as_deref() == Some("project");
    let rival = stated(finding, "matchedDomain").map(|site| site.to_ascii_lowercase());
    let rival = rival.filter(|site| !site.is_empty());
    let is_rival =
        relationship.as_deref() == Some("competing") && owned.as_deref() == Some("false");
    Link {
        position: place(position),
        is_own: is_marked || stands_on(domain),
        is_competing: is_rival && rival.is_some_and(|site| stands_on(&site)),
        host,
    }
}

/// Whether a host is a site or stands below it.
fn is_on(host: &str, site: &str) -> bool {
    let before = host.strip_suffix(site);
    before.is_some_and(|before| before.is_empty() || before.ends_with('.'))
}

/// An address after its `http://` or `https://`, in whatever case that is written.
fn after_scheme(address: &str) -> Option<&str> {
    let (scheme, rest) = address.split_once("://")?;
    let is_web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    is_web.then_some(rest)
}

/// The host of an address written in plain letters, with or without a port, without dots at its end.
fn plain_host(address: &str) -> Option<String> {
    let address = address.to_ascii_lowercase();
    let rest = after_scheme(&address)?;
    let is_plain = |letter: char| matches!(letter, 'a'..='z' | '0'..='9' | '.' | '-');
    let end = rest.find(|letter| !is_plain(letter)).unwrap_or(rest.len());
    let (host, rest) = rest.split_at(end);
    let after_port = match rest.strip_prefix(':') {
        Some(port) => {
            let after = port.trim_start_matches(|digit: char| digit.is_ascii_digit());
            (after.len() < port.len()).then_some(after)?
        }
        None => rest,
    };
    let is_whole = after_port.is_empty() || after_port.starts_with(['/', '#', '?']);
    (is_whole && !host.is_empty()).then(|| host.trim_end_matches('.').to_owned())
}

/// The page of a link, when it is an address on the web.
fn citation(position: usize, finding: &Value) -> Option<Citation> {
    let address = finding.get("url")?.as_str()?;
    let rest = after_scheme(address)?;
    let written = rest.split(['/', '#', '?']).next()?;
    if written.is_empty() {
        return None;
    }
    let page = address.split('#').next()?.to_owned();
    let parsed = Url::parse(&page).ok();
    let host = parsed.as_ref().and_then(Url::host_str);
    let host = host.unwrap_or(written).to_lowercase();
    let site = host.strip_prefix("www.").unwrap_or(&host);
    let title = text_of(finding.get("label")).unwrap_or_default();
    let title = trimmed(&title);
    Some(Citation {
        position: place(position),
        page_key: sha256_of(&page),
        site: site.to_owned(),
        page,
        title: (!title.is_empty()).then(|| title.to_owned()),
        relationship: stated(finding, "relationship"),
        matched: stated(finding, "matchedDomain").map(|site| site.to_ascii_lowercase()),
    })
}

/// The SHA-256 of a text, as 64 lower-case hexadecimal digits.
pub(crate) fn sha256_of(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    let digits = String::with_capacity(64);
    digest.iter().fold(digits, |mut digits, byte| {
        let _ = write!(digits, "{byte:02x}");
        digits
    })
}
