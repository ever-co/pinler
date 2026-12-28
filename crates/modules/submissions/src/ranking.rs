// SPDX-License-Identifier: Apache-2.0
//! The ranking of destinations for a product: by a working route and fit, never by popularity alone, each score with
//! the reasons behind it. The replacements of an entry, the sites answers cite that no playbook covers and the lists
//! that prepared lists link to are read from the same catalog.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::slice;

use ever_pinler_destination_api::{Automation, Method, Playbook};
use ever_pinler_destinations::handoff::site_host;
use ever_pinler_destinations::{
    Eligibility, FactSource, check_eligibility, compare_names, effective_automation,
    github_repository, is_stale,
};
use ever_pinler_research_data_api::CITATION_WINDOW_DAYS;
use ever_pinler_submissions_api::ProductKind;
use time::OffsetDateTime;
use url::Url;

use crate::operators::Operators;
use crate::summary::Figures;
use crate::tables::kinds::{FoundKind, Goal, State};

/// The sentence of a goal that is none of the three.
pub(crate) const UNKNOWN_GOAL: &str = "Unknown ranking goal. Use fit, authority or reach.";
/// The sentence of an entry that is neither removed nor declined.
pub(crate) const NOT_REPLACEABLE: &str = "Only a removed or declined entry has replacements.";
/// The most destinations suggested in place of one entry.
pub(crate) const REPLACEMENTS: usize = 3;

/// The states of an entry that leave its slot open.
const REPLACEABLE: [State; 2] = [State::Declined, State::Removed];

/// What the ranking reads of the product.
#[derive(Debug, Clone)]
pub(crate) struct Product {
    pub(crate) kind: ProductKind,
    pub(crate) categories: Vec<String>,
    pub(crate) summary: String,
    pub(crate) facts: FactSource,
}

/// An entry of the project that is not closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenEntry {
    pub(crate) id: String,
    pub(crate) state: State,
}

/// Where the project stands: its entries that are not closed by destination, how often its answers cited each site,
/// and the newest readings of sites.
#[derive(Debug, Clone, Default)]
pub(crate) struct Standing {
    pub(crate) open: HashMap<String, OpenEntry>,
    pub(crate) cited: HashMap<String, u64>,
    pub(crate) measured: HashMap<String, Figures>,
}

/// A listing a destination needs before it takes the product.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Blocker {
    pub(crate) destination_id: String,
    pub(crate) name: String,
    pub(crate) state: String,
}

/// The figures of a destination's own site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Measurement {
    pub(crate) site: String,
    pub(crate) figures: Figures,
}

/// One destination with its score and the reasons for it.
#[derive(Debug, Clone)]
pub(crate) struct Ranked<'a> {
    pub(crate) playbook: &'a Playbook,
    pub(crate) score: i64,
    pub(crate) reasons: Vec<String>,
    pub(crate) eligibility: Eligibility,
    pub(crate) blocked_by: Vec<Blocker>,
    pub(crate) submission: Option<OpenEntry>,
    pub(crate) measurement: Option<Measurement>,
    /// Two other sites of its operator come first, so this one is not offered.
    pub(crate) held: bool,
}

impl Ranked<'_> {
    /// Whether an entry can be prepared for it: it takes entries, the project has no open entry there, and the
    /// product qualifies.
    pub(crate) fn is_open(&self) -> bool {
        let takes_entries = self.playbook.method != Method::None;
        takes_entries && self.submission.is_none() && self.eligibility.eligible
    }
}

/// A host in lower case without `www.`.
fn bare_host(host: &str) -> String {
    let lower = host.to_lowercase();
    lower
        .strip_prefix("www.")
        .map_or_else(|| lower.clone(), str::to_owned)
}

/// The host of an address, bare, or none for text that is no address.
fn host_of(address: &str) -> Option<String> {
    let parsed = Url::parse(address).ok()?;
    parsed.host_str().map(bare_host)
}

/// The site of a destination that answers can cite. A list on GitHub shares its host with every other repository, so
/// only a destination with a site of its own has one.
pub(crate) fn own_site(playbook: &Playbook) -> Option<String> {
    let host = host_of(&playbook.url)?;
    (host != "github.com").then_some(host)
}

/// The words of some texts that say something: letters and digits, more than two of them, in lower case.
fn words<'a>(texts: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    let mut found = HashSet::new();
    for text in texts {
        let lower = text.to_lowercase();
        let parts =
            lower.split(|letter: char| !letter.is_ascii_lowercase() && !letter.is_ascii_digit());
        found.extend(parts.filter(|word| word.len() > 2).map(str::to_owned));
    }
    found
}

/// A whole number of points from a measured amount, rounded as the old code rounded.
fn points(amount: u64, weight: f64, most: i64) -> i64 {
    let amount = f64::from(u32::try_from(amount).unwrap_or(u32::MAX));
    let scaled = ((amount + 1.0).log2() * weight).round();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the value is a rounded logarithm of a 32-bit number, far inside the range"
    )]
    let whole = scaled as i64;
    whole.min(most)
}

fn review_days(days: u32) -> String {
    match days {
        0 => "the day".to_owned(),
        1 => "one day".to_owned(),
        more => format!("{more} days"),
    }
}

fn times_cited(count: u64) -> String {
    if count == 1 {
        return "once".to_owned();
    }
    format!("{count} times")
}

/// Who sends an entry. The registry trusts the GitHub login that owns the server, so the person's agent publishes it,
/// never Pinler.
fn sending_reason(method: Method, automation: Automation) -> &'static str {
    if method == Method::RegistryApi {
        return "Pinler prepares the entry and your agent publishes it with your own GitHub login.";
    }
    if automation == Automation::Automatic {
        return "Pinler can send the entry after you approve it.";
    }
    "Pinler prepares the entry and you send it."
}

/// Whether an entry in this state stands where a requirement asks.
fn reaches(state: State, required: &str) -> bool {
    let reached: &[State] = match required {
        "sent" => &[State::Sent, State::Accepted, State::Listed],
        "accepted" => &[State::Accepted, State::Listed],
        "listed" => &[State::Listed],
        _ => &[],
    };
    reached.contains(&state)
}

/// The listings a destination needs first that the project does not have yet.
fn blockers(
    playbook: &Playbook,
    catalogue: &[Playbook],
    open: &HashMap<String, OpenEntry>,
) -> Vec<Blocker> {
    let missing = playbook.requires.iter().filter(|requirement| {
        let state = open.get(&requirement.destination).map(|entry| entry.state);
        !state.is_some_and(|state| reaches(state, &requirement.state))
    });
    let named = missing.map(|requirement| {
        let needed = catalogue
            .iter()
            .find(|item| item.id == requirement.destination);
        let name = needed.map_or_else(|| requirement.destination.clone(), |item| item.name.clone());
        Blocker {
            destination_id: requirement.destination.clone(),
            name,
            state: requirement.state.clone(),
        }
    });
    named.collect()
}

/// A score as it is made, with its reasons in the order they were found.
struct Scoring {
    score: i64,
    reasons: Vec<String>,
}

impl Scoring {
    fn add(&mut self, points: i64, reason: Option<String>) {
        self.score += points;
        self.reasons.extend(reason);
    }

    /// The topics of the destination that the product speaks of.
    fn topics(&mut self, playbook: &Playbook, product: &Product) {
        let about = product.categories.iter().map(String::as_str);
        let about = about.chain([product.kind.as_str(), product.summary.as_str()]);
        let interests = words(about);
        let shared: Vec<&str> = playbook
            .topics
            .iter()
            .map(String::as_str)
            .filter(|topic| words([*topic]).iter().any(|word| interests.contains(word)))
            .collect();
        if shared.is_empty() {
            return;
        }
        let points = 10 * i64::try_from(shared.len()).unwrap_or(i64::MAX / 20);
        self.add(points, Some(format!("Covers {}.", shared.join(", "))));
    }

    /// The outside pull requests a list merged lately.
    fn merged(&mut self, playbook: &Playbook) {
        let Some(throughput) = &playbook.throughput else {
            return;
        };
        let merged = throughput.merged_pull_requests90d;
        let day = &throughput.measured_at;
        if merged == 0 {
            let reason = format!("Merged no outside pull requests in the 90 days to {day}.");
            self.add(-25, Some(reason));
            return;
        }
        let reason = format!("Merged {merged} outside pull requests in the 90 days to {day}.");
        self.add(points(u64::from(merged), 4.0, 30), Some(reason));
    }

    /// A site the project's AI answers already cite is where a listing can be seen by those answers.
    fn cited(&mut self, site: Option<&str>, cited: &HashMap<String, u64>) {
        let Some(site) = site else {
            return;
        };
        let citations = cited.get(site).copied().unwrap_or_default();
        if citations == 0 {
            return;
        }
        let times = times_cited(citations);
        let reason = format!(
            "AI answers in this project cited {site} {times} in the last {CITATION_WINDOW_DAYS} days."
        );
        self.add(points(citations, 5.0, 20), Some(reason));
    }
}

/// The score of one destination for the product, with the reasons behind it.
fn assess<'a>(
    playbook: &'a Playbook,
    catalogue: &[Playbook],
    product: &Product,
    standing: &Standing,
    now: OffsetDateTime,
) -> Ranked<'a> {
    let mut scoring = Scoring {
        score: 10,
        reasons: Vec::new(),
    };
    scoring.topics(playbook, product);
    scoring.merged(playbook);
    let site = own_site(playbook);
    scoring.cited(site.as_deref(), &standing.cited);
    if let Some(review) = &playbook.review {
        let days = review_days(review.days);
        let read = &review.read_at;
        let reason = format!("Says it reviews entries within {days} (read {read}).");
        scoring.add(0, Some(reason));
    }
    let automation = effective_automation(playbook, now);
    let sending = sending_reason(playbook.method, automation).to_owned();
    let automatic = if automation == Automation::Automatic {
        8
    } else {
        0
    };
    scoring.add(automatic, Some(sending));
    if is_stale(playbook, now) {
        scoring.add(-5, None);
    }
    let eligibility = check_eligibility(playbook, &product.facts, now);
    let meets = eligibility.eligible && eligibility.unknown.is_empty();
    let met = meets.then(|| "Your product meets its published requirements.".to_owned());
    scoring.add(if eligibility.eligible { 0 } else { -40 }, met);
    let blocked_by = blockers(playbook, catalogue, &standing.open);
    for blocker in &blocked_by {
        let (state, name) = (&blocker.state, &blocker.name);
        scoring.add(0, Some(format!("Needs a {state} entry on {name} first.")));
    }
    if !blocked_by.is_empty() {
        scoring.add(-10, None);
    }
    let measurement = site.map(|site| {
        let figures = standing.measured.get(&site).cloned().unwrap_or_default();
        Measurement { site, figures }
    });
    Ranked {
        playbook,
        score: scoring.score,
        reasons: scoring.reasons,
        eligibility,
        blocked_by,
        submission: standing.open.get(&playbook.id).cloned(),
        measurement,
        held: false,
    }
}

/// The destinations that take this kind of product and are open, in the order of the catalog.
fn fitting(
    catalogue: &[Playbook],
    kind: ProductKind,
    now: OffsetDateTime,
) -> impl Iterator<Item = &Playbook> {
    let takes = move |playbook: &&Playbook| playbook.accepts(kind);
    let open =
        move |playbook: &&Playbook| effective_automation(playbook, now) != Automation::Closed;
    catalogue.iter().filter(takes).filter(open)
}

/// The own sites of the destinations a ranking holds, each once: the sites whose readings it shows.
pub(crate) fn sites_to_measure(
    catalogue: &[Playbook],
    kind: ProductKind,
    now: OffsetDateTime,
) -> Vec<String> {
    let mut sites: Vec<String> = Vec::new();
    for site in fitting(catalogue, kind, now).filter_map(own_site) {
        if !sites.contains(&site) {
            sites.push(site);
        }
    }
    sites
}

/// The figure a goal orders by: none for fit and for a site without that reading.
fn goal_figure(ranked: &Ranked<'_>, goal: Goal) -> Option<f64> {
    let figures = &ranked.measurement.as_ref()?.figures;
    let reading = match goal {
        Goal::Fit => None,
        Goal::Authority => figures.referring_domains.as_ref(),
        Goal::Reach => figures.monthly_visits.as_ref(),
    };
    reading?.value.as_f64()
}

fn by_fit(one: &Ranked<'_>, other: &Ranked<'_>) -> Ordering {
    let score = other.score.cmp(&one.score);
    score.then_with(|| compare_names(&one.playbook.name, &other.playbook.name))
}

/// Measured sites lead by the goal's figure. An unmeasured site is never given a guessed figure, so it keeps its fit
/// order behind them.
fn by_goal(goal: Goal, one: &Ranked<'_>, other: &Ranked<'_>) -> Ordering {
    match (goal_figure(one, goal), goal_figure(other, goal)) {
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (Some(first), Some(second)) => match second.partial_cmp(&first) {
            Some(Ordering::Equal) | None => by_fit(one, other),
            Some(order) => order,
        },
        (None, None) => by_fit(one, other),
    }
}

/// The ranking with at most two sites of each operator among those an entry can be prepared for. The others follow at
/// the end, in their order, each saying which two come before it.
fn two_of_each_operator<'a>(
    ranked: Vec<Ranked<'a>>,
    mut operators: Operators<'a>,
) -> Vec<Ranked<'a>> {
    let mut offered = Vec::with_capacity(ranked.len());
    let mut held = Vec::new();
    for mut item in ranked {
        let admitted = if item.is_open() {
            operators.admit(item.playbook)
        } else {
            Ok(())
        };
        match admitted {
            Ok(()) => offered.push(item),
            Err(taken) => {
                item.reasons.push(taken.reason());
                item.held = true;
                held.push(item);
            }
        }
    }
    offered.extend(held);
    offered
}

/// Every open destination that takes the product, best first for the goal, with at most two sites of one operator
/// before the rest.
pub(crate) fn rank<'a>(
    catalogue: &'a [Playbook],
    product: &Product,
    standing: &Standing,
    goal: Goal,
    now: OffsetDateTime,
) -> Vec<Ranked<'a>> {
    let assessed = fitting(catalogue, product.kind, now)
        .map(|playbook| assess(playbook, catalogue, product, standing, now));
    let mut ranked: Vec<Ranked<'a>> = assessed.collect();
    ranked.sort_by(|one, other| by_goal(goal, one, other));
    let used = standing.open.keys().map(String::as_str);
    two_of_each_operator(ranked, Operators::of(catalogue, used))
}

/// An entry of the project, closed or not, for the choice of replacements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Taken {
    pub(crate) id: String,
    pub(crate) destination_id: String,
    pub(crate) state: State,
}

/// Why an entry has no replacements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoReplacements {
    /// The project has no such entry.
    Missing,
    /// The entry is neither removed nor declined.
    StillUsed,
}

/// The destinations to try in place of a removed or declined entry: the next of the ranking, those of the entry's kind
/// first, leaving out every destination the project has an entry for, does not qualify for or cannot use yet, and a
/// third site of one operator.
pub(crate) fn replacements<'a>(
    ranked: Vec<Ranked<'a>>,
    catalogue: &[Playbook],
    taken: &[Taken],
    entry: &str,
) -> Result<Vec<Ranked<'a>>, NoReplacements> {
    let replaced = taken.iter().find(|row| row.id == entry);
    let replaced = replaced.ok_or(NoReplacements::Missing)?;
    if !REPLACEABLE.contains(&replaced.state) {
        return Err(NoReplacements::StillUsed);
    }
    let used: HashSet<&str> = taken
        .iter()
        .map(|row| row.destination_id.as_str())
        .collect();
    let gone = catalogue
        .iter()
        .find(|item| item.id == replaced.destination_id);
    let kind = gone.map(|item| item.kind);
    let ready = ranked.into_iter().filter(|item| {
        let free = !used.contains(item.playbook.id.as_str());
        free && item.eligibility.eligible && item.blocked_by.is_empty() && !item.held
    });
    let (same, other): (Vec<_>, Vec<_>) = ready.partition(|item| Some(item.playbook.kind) == kind);
    let mut chosen = same;
    chosen.extend(other);
    chosen.truncate(REPLACEMENTS);
    Ok(chosen)
}

/// Whether a site is the product's own or one of its subdomains: never a place to list it.
fn owned_by(site: &str, owned: &[String]) -> bool {
    owned.iter().any(|host| {
        site == host
            || site
                .strip_suffix(host.as_str())
                .is_some_and(|rest| rest.ends_with('.'))
    })
}

/// The hosts of the product: the project's domain and the website of its profile.
pub(crate) fn owned_hosts(domain: &str, website: Option<&str>) -> Vec<String> {
    let mut owned = vec![bare_host(domain)];
    owned.extend(website.and_then(host_of));
    owned
}

/// A site the answers cite that no playbook covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) site: String,
    pub(crate) citations: u64,
}

/// The cited sites that no playbook covers, GitHub and the product's own sites left out, the most cited first.
pub(crate) fn candidates(
    cited: impl IntoIterator<Item = Candidate>,
    catalogue: &[Playbook],
    owned: &[String],
) -> Vec<Candidate> {
    let known: HashSet<String> = catalogue.iter().filter_map(own_site).collect();
    let open = cited.into_iter().filter(|item| {
        let site = item.site.as_str();
        site != "github.com" && !known.contains(site) && !owned_by(site, owned)
    });
    let mut found: Vec<Candidate> = open.collect();
    found.sort_by(|one, other| {
        let most = other.citations.cmp(&one.citations);
        most.then_with(|| compare_names(&one.site, &other.site))
    });
    found
}

/// The `owner/name` of a GitHub address in lower case, or none.
fn repository_key(address: Option<&str>) -> Option<String> {
    let repository = github_repository(address)?;
    Some(format!("{}/{}", repository.owner, repository.repo).to_lowercase())
}

/// Every repository the catalog stands for: where entries go, where issues go, and the page people read.
fn catalog_repositories(catalogue: &[Playbook]) -> HashSet<String> {
    let mut names = HashSet::new();
    for playbook in catalogue {
        if let Some(target) = &playbook.target {
            names.insert(target.repository().to_lowercase());
        }
        if let Some(issue) = &playbook.issue {
            names.insert(issue.repository.to_lowercase());
        }
        names.extend(repository_key(Some(&playbook.url)));
    }
    names
}

/// What an address proposed for the catalog names: a list on GitHub by its repository, or a site by its host. None for
/// an address that names neither.
pub(crate) fn proposed(url: &str) -> Option<(FoundKind, String)> {
    let host = site_host(url)?;
    if host == "github.com" {
        return repository_key(Some(url)).map(|key| (FoundKind::List, key));
    }
    host.contains('.').then_some((FoundKind::Site, host))
}

/// The destination of the catalog that stands for a proposed one, or none while the catalog does not hold it.
pub(crate) fn in_catalog<'a>(
    kind: FoundKind,
    key: &str,
    catalogue: &'a [Playbook],
) -> Option<&'a Playbook> {
    catalogue.iter().find(|playbook| match kind {
        FoundKind::Site => own_site(playbook).as_deref() == Some(key),
        FoundKind::List => catalog_repositories(slice::from_ref(playbook)).contains(key),
    })
}

/// A list a prepared list links to, as Pinler last read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkedList {
    pub(crate) repository: String,
    pub(crate) url: String,
    /// The catalog lists that link to it: id and name.
    pub(crate) linked_from: Vec<(String, String)>,
}

/// One reading of the lists a prepared list links to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListReading {
    pub(crate) entry: String,
    pub(crate) destination_id: String,
    pub(crate) lists: Vec<String>,
}

/// The lists that the lists of the project's entries link to, from the newest reading of each entry, read newest
/// first. Lists with a playbook and the product's own repository are left out; the most linked come first.
pub(crate) fn linked_lists(
    readings: impl IntoIterator<Item = ListReading>,
    catalogue: &[Playbook],
    product_repository: Option<&str>,
) -> Vec<LinkedList> {
    let known = catalog_repositories(catalogue);
    let product = repository_key(product_repository);
    let mut read: HashSet<String> = HashSet::new();
    let mut found: Vec<LinkedList> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    for reading in readings {
        if !read.insert(reading.entry.clone()) {
            continue;
        }
        let Some(source) = catalogue
            .iter()
            .find(|item| item.id == reading.destination_id)
        else {
            continue;
        };
        for repository in reading.lists {
            let key = repository.to_lowercase();
            if known.contains(&key) || product.as_deref() == Some(key.as_str()) {
                continue;
            }
            let place = *places.entry(key).or_insert_with(|| {
                let url = format!("https://github.com/{repository}");
                found.push(LinkedList {
                    repository,
                    url,
                    linked_from: Vec::new(),
                });
                found.len() - 1
            });
            let Some(list) = found.get_mut(place) else {
                continue;
            };
            let counted = list.linked_from.iter().any(|(id, _)| *id == source.id);
            if !counted {
                list.linked_from
                    .push((source.id.clone(), source.name.clone()));
            }
        }
    }
    found.sort_by(|one, other| {
        let most = other.linked_from.len().cmp(&one.linked_from.len());
        most.then_with(|| compare_names(&one.repository, &other.repository))
    });
    found
}
