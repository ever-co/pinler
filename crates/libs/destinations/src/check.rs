// SPDX-License-Identifier: Apache-2.0
//! The rules of a playbook file. Each refusal keeps the field, the code and the words the old reader gave, so a
//! contributor reads the same sentence from both; the fields the catalog added since follow the same rules.

use std::sync::LazyLock;

use ever_pinler_destination_api::Playbook;
use ever_pinler_text_rules::length::utf16_units;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use url::Url;

use crate::freshness;
use crate::render::TEMPLATE_FIELDS;
use ever_pinler_text_rules::characters;

/// The sentences of the rules across fields, as contributors read them.
pub mod sentences {
    /// A template names a field no template may use.
    pub const TEMPLATE_FIELDS: &str = "Templates may only use the documented profile fields.";
    /// The entry template starts with a bullet.
    pub const BULLET: &str = "Leave the list bullet out of the entry template.";
    /// A search address that places a field other than encoded, or leaves its host to a field.
    pub const SEARCH_ADDRESS: &str =
        "A search address is an https address that places profile fields as {{field|url}}.";
    /// A search match that places other fields.
    pub const SEARCH_MATCH: &str =
        "A search match places only repository or website fields, such as {{fullName}}.";
    /// An eligibility rule that compares nothing.
    pub const RULE_COMPARES: &str = "An eligibility rule needs min, max, present or equals.";
    /// A day that does not exist.
    pub const DAY: &str = "Give a day that exists, as YYYY-MM-DD.";
    /// A form field without a limit.
    pub const FIELD_LIMIT: &str = "A form field gives min or max.";
    /// A pull request destination without its parts.
    pub const PULL_REQUEST: &str =
        "A pull request destination needs a target and pull request text.";
    /// A Markdown list without its line.
    pub const LIST_ENTRY: &str = "A Markdown list needs an entry template.";
    /// A list of one section that does not name it.
    pub const SINGLE_SECTION: &str = "A single-section list names its section.";
    /// An issue destination without its text.
    pub const ISSUE: &str = "An issue destination needs issue text.";
    /// A form destination without its address.
    pub const FORM: &str = "A form destination needs the form address.";
    /// A registry destination without its API.
    pub const REGISTRY: &str = "A registry destination names its API.";
    /// An agent destination without its routes.
    pub const AGENTS: &str = "An agent destination names its routes.";
    /// A search on another site.
    pub const OWN_SITE: &str = "A search address is on the destination's own site.";
    /// An automatic route that a person sends.
    pub const AUTOMATIC_ROUTE: &str = "Only pull request and registry routes can be automatic.";
    /// An automatic playbook nobody checked.
    pub const AUTOMATIC_UNVERIFIED: &str = "An unverified playbook cannot be automatic.";
    /// An automatic route for a destination that refuses generated text.
    pub const AUTOMATIC_FORBIDDEN: &str =
        "A destination that forbids generated text is prepared for the person, never automatic.";
    /// A GitHub id that names another repository.
    pub const GITHUB_ID: &str = "A GitHub destination ID matches its repository.";
}

/// The kinds of product.
pub const PRODUCT_KINDS: &[&str] = &[
    "mcp-server",
    "ai-agent",
    "library",
    "cli",
    "developer-tool",
    "web-app",
    "saas",
    "api",
    "dataset",
    "plugin",
    "mobile-app",
    "desktop-app",
    "template",
    "other",
];
const DESTINATION_KINDS: &[&str] = &["curated-list", "registry", "directory", "launch-platform"];
/// The ways a destination takes entries. The old reader knew all but `agent-api`.
pub const METHODS: &[&str] = &[
    "github-pull-request",
    "github-issue",
    "registry-api",
    "web-form",
    "agent-api",
    "none",
];
const AUTOMATION: &[&str] = &["automatic", "prepared", "closed"];
/// The facts an eligibility rule compares. The old reader knew the first nine.
pub const FACTS: &[&str] = &[
    "repository.ageDays",
    "repository.stars",
    "repository.forks",
    "repository.license",
    "repository.archived",
    "repository.releaseCount",
    "repository.firstReleaseAgeDays",
    "repository.lastPushDays",
    "profile.openSource",
    "site.domainRating",
    "site.domainAgeDays",
    "profile.hasFreePlan",
    "profile.language",
    "profile.inBeta",
    "contact.emailMatchesDomain",
];
const LINK_KINDS: &[&str] = &["followed", "not-followed", "sponsored", "followed-if"];
const FORM_FIELDS: &[&str] = &[
    "name",
    "tagline",
    "short",
    "description",
    "feature",
    "story",
    "priceText",
    "message",
];
const SIGN_IN: &[&str] = &[
    "google",
    "github",
    "email",
    "x",
    "linkedin",
    "apple",
    "microsoft",
    "other",
];

#[expect(clippy::expect_used, reason = "patterns written in the code")]
static ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(github|registry|directory|platform):[a-z0-9][a-z0-9._/-]{0,158}$")
        .expect("a pattern")
});
const ID_SHOWN: &str = r"/^(github|registry|directory|platform):[a-z0-9][a-z0-9._\/-]{0,158}$/";
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static REPOSITORY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9._-]{1,100}$").expect("a pattern")
});
const REPOSITORY_SHOWN: &str = r"/^[A-Za-z0-9][A-Za-z0-9-]{0,38}\/[A-Za-z0-9._-]{1,100}$/";
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static FILE_CHARACTERS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9._/{}-]{1,200}$").expect("a pattern"));
const FILE_SHOWN: &str = r"/^(?!\/)(?!.*\.\.)[A-Za-z0-9._\/{}-]{1,200}$/";
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static DAY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$").expect("a pattern"));
const DAY_SHOWN: &str = r"/^\d{4}-\d{2}-\d{2}$/";
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static OPERATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9]+(-[a-z0-9]+)*$").expect("a pattern"));
const OPERATOR_SHOWN: &str = r"/^[a-z0-9]+(-[a-z0-9]+)*$/";
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static HOST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9.-]+$").expect("a pattern"));
const HOST_SHOWN: &str = r"/^[a-z0-9.-]+$/";
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static PLACEHOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{\s*([A-Za-z]+)(\|json|\|url)?\s*\}\}").expect("a pattern"));
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static URL_PLACEHOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{\s*([A-Za-z]+)\|url\s*\}\}").expect("a pattern"));
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static BULLET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[-*+]\s").expect("a pattern"));
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static GITHUB_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^github:([^/]+/[^/]+)$").expect("a pattern"));

/// One thing wrong with a playbook file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    /// The members and places to the field, empty for the whole file.
    pub path: Vec<Value>,
    /// The kind of refusal: `invalid_type`, `too_small`, `custom` and the others of the old reader.
    pub code: String,
    /// What is wrong.
    pub message: String,
    /// Later rules are not checked after this one.
    #[serde(skip)]
    aborts: bool,
}

impl Issue {
    /// The issue as one line: the path joined by dots, a space, the message.
    #[must_use]
    pub fn line(&self) -> String {
        let parts: Vec<String> = self.path.iter().map(path_part).collect();
        format!("{} {}", parts.join("."), self.message)
    }
}

fn path_part(part: &Value) -> String {
    match part {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The issues found so far, and where the reader is.
#[derive(Default)]
struct Run {
    issues: Vec<Issue>,
    path: Vec<Value>,
}

impl Run {
    fn issue(&mut self, code: &str, message: impl Into<String>, aborts: bool) {
        self.issues.push(Issue {
            path: self.path.clone(),
            code: code.to_owned(),
            message: message.into(),
            aborts,
        });
    }

    fn custom(&mut self, message: &str) {
        self.issue("custom", message, false);
    }

    fn mark(&self) -> usize {
        self.issues.len()
    }

    fn aborted_since(&self, mark: usize) -> bool {
        self.issues[mark..].iter().any(|issue| issue.aborts)
    }

    fn inside<T>(&mut self, part: Value, check: impl FnOnce(&mut Self) -> T) -> T {
        self.path.push(part);
        let result = check(self);
        self.path.pop();
        result
    }
}

fn received(value: Option<&Value>) -> &'static str {
    match value {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

fn invalid_type(run: &mut Run, expected: &str, value: Option<&Value>) {
    let message = format!(
        "Invalid input: expected {expected}, received {}",
        received(value)
    );
    run.issue("invalid_type", message, true);
}

fn quoted(values: &[&str], between: &str) -> String {
    let each: Vec<String> = values.iter().map(|value| format!("\"{value}\"")).collect();
    each.join(between)
}

fn string<'v>(run: &mut Run, value: Option<&'v Value>) -> Option<&'v str> {
    if let Some(Value::String(text)) = value {
        return Some(text);
    }
    invalid_type(run, "string", value);
    None
}

fn lengths(run: &mut Run, text: &str, min: usize, max: usize) {
    let length = utf16_units(text);
    if length < min {
        let message = format!("Too small: expected string to have >={min} characters");
        run.issue("too_small", message, false);
    }
    if length > max {
        let message = format!("Too big: expected string to have <={max} characters");
        run.issue("too_big", message, false);
    }
}

fn text(run: &mut Run, value: Option<&Value>, max: usize) -> Option<Value> {
    let trimmed = characters::trim(string(run, value)?);
    lengths(run, trimmed, 1, max);
    Some(Value::from(trimmed))
}

fn bounded(run: &mut Run, value: Option<&Value>, min: usize, max: usize) -> Option<Value> {
    let raw = string(run, value)?;
    lengths(run, raw, min, max);
    Some(Value::from(raw))
}

fn pattern(run: &mut Run, value: Option<&Value>, rule: &Regex, shown: &str) -> Option<Value> {
    let raw = string(run, value)?;
    if !rule.is_match(raw) {
        let message = format!("Invalid string: must match pattern {shown}");
        run.issue("invalid_format", message, false);
    }
    Some(Value::from(raw))
}

fn limited_pattern(
    run: &mut Run,
    value: Option<&Value>,
    (rule, shown): (&Regex, &str),
    max: usize,
) -> Option<Value> {
    let read = pattern(run, value, rule, shown)?;
    lengths(run, read.as_str().unwrap_or_default(), 0, max);
    Some(read)
}

fn file_path(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let raw = string(run, value)?;
    let inside = !raw.starts_with('/') && !raw.contains("..");
    if !inside || !FILE_CHARACTERS.is_match(raw) {
        let message = format!("Invalid string: must match pattern {FILE_SHOWN}");
        run.issue("invalid_format", message, false);
    }
    Some(Value::from(raw))
}

/// A day as `YYYY-MM-DD`. The old reader took a day that does not exist, such as `2026-13-45`, and its playbook never
/// became stale; this one refuses it.
fn day(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let mark = run.mark();
    let read = pattern(run, value, &DAY, DAY_SHOWN)?;
    let exists = read.as_str().and_then(freshness::day).is_some();
    if run.mark() == mark && !exists {
        run.custom(sentences::DAY);
    }
    Some(read)
}

fn secure_address(text: &str) -> Option<Url> {
    let address = Url::parse(text).ok()?;
    (address.scheme() == "https").then_some(address)
}

/// An https address of at most 2048 characters. An address that reads is kept without the white space around it.
fn https(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let raw = string(run, value)?;
    let trimmed = characters::trim(raw);
    let reads = Url::parse(trimmed).is_ok();
    if secure_address(trimmed).is_none() {
        run.issue("invalid_format", "Invalid URL", false);
    }
    let kept = if reads { trimmed } else { raw };
    lengths(run, kept, 0, 2048);
    Some(Value::from(kept))
}

fn whole_number(run: &mut Run, value: Option<&Value>) -> Option<i64> {
    let Some(number) = value.and_then(Value::as_f64) else {
        invalid_type(run, "number", value);
        return None;
    };
    if number.fract() != 0.0 {
        let message = "Invalid input: expected int, received number";
        run.issue("invalid_type", message, true);
        return None;
    }
    #[expect(clippy::cast_possible_truncation, reason = "a whole number")]
    let whole = number as i64;
    Some(whole)
}

fn integer(run: &mut Run, value: Option<&Value>, min: i64, max: Option<i64>) -> Option<Value> {
    let whole = whole_number(run, value)?;
    if whole < min {
        let message = format!("Too small: expected number to be >={min}");
        run.issue("too_small", message, false);
    }
    if let Some(max) = max
        && whole > max
    {
        let message = format!("Too big: expected number to be <={max}");
        run.issue("too_big", message, false);
    }
    Some(Value::from(whole))
}

fn positive(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let whole = whole_number(run, value)?;
    if whole <= 0 {
        run.issue("too_small", "Too small: expected number to be >0", false);
    }
    Some(Value::from(whole))
}

fn number(run: &mut Run, value: Option<&Value>, min: Option<f64>) -> Option<Value> {
    let Some(found) = value.filter(|one| one.is_number()) else {
        invalid_type(run, "number", value);
        return None;
    };
    let below = min.zip(found.as_f64()).is_some_and(|(min, one)| one < min);
    if below {
        run.issue("too_small", "Too small: expected number to be >=0", false);
    }
    Some(found.clone())
}

fn boolean(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    if let Some(Value::Bool(flag)) = value {
        return Some(Value::Bool(*flag));
    }
    invalid_type(run, "boolean", value);
    None
}

fn one_of(run: &mut Run, value: Option<&Value>, values: &[&str]) -> Option<Value> {
    let found = value
        .and_then(Value::as_str)
        .filter(|one| values.contains(one));
    if let Some(found) = found {
        return Some(Value::from(found));
    }
    let message = match values {
        [only] => format!("Invalid input: expected \"{only}\""),
        _ => format!("Invalid option: expected one of {}", quoted(values, "|")),
    };
    run.issue("invalid_value", message, true);
    None
}

fn array(
    run: &mut Run,
    value: Option<&Value>,
    (min, max): (usize, usize),
    item: impl Fn(&mut Run, Option<&Value>) -> Option<Value>,
) -> Option<Value> {
    let Some(Value::Array(items)) = value else {
        invalid_type(run, "array", value);
        return None;
    };
    let mark = run.mark();
    let mut read = Vec::new();
    for (index, one) in items.iter().enumerate() {
        let checked = run.inside(Value::from(index), |run| item(run, Some(one)));
        read.extend(checked);
    }
    if run.aborted_since(mark) {
        return Some(Value::Array(read));
    }
    if items.len() < min {
        let message = format!("Too small: expected array to have >={min} items");
        run.issue("too_small", message, false);
    }
    if items.len() > max {
        let message = format!("Too big: expected array to have <={max} items");
        run.issue("too_big", message, false);
    }
    Some(Value::Array(read))
}

type Check<'a> = &'a dyn Fn(&mut Run, Option<&Value>) -> Option<Value>;

/// The members of an object, each checked in the order of the old reader.
struct Members<'v, 'r> {
    run: &'r mut Run,
    given: &'v Map<String, Value>,
    read: Map<String, Value>,
    known: Vec<&'static str>,
}

impl Members<'_, '_> {
    fn required(&mut self, key: &'static str, check: Check<'_>) {
        self.known.push(key);
        let given = self.given.get(key);
        let read = self.run.inside(Value::from(key), |run| check(run, given));
        if let Some(read) = read {
            self.read.insert(key.to_owned(), read);
        }
    }

    fn optional(&mut self, key: &'static str, check: Check<'_>) {
        if self.given.contains_key(key) {
            self.required(key, check);
            return;
        }
        self.known.push(key);
    }

    fn defaulted(&mut self, key: &'static str, default: Value, check: Check<'_>) {
        if self.given.contains_key(key) {
            self.required(key, check);
            return;
        }
        self.known.push(key);
        self.read.insert(key.to_owned(), default);
    }
}

/// An object with exactly these members: `rules` checks the members, then the members nobody knows are refused, then
/// `refine` runs unless an issue stopped the reading.
fn strict(
    run: &mut Run,
    value: Option<&Value>,
    rules: impl FnOnce(&mut Members<'_, '_>),
    refine: impl FnOnce(&mut Run, &Map<String, Value>),
) -> Option<Value> {
    let Some(Value::Object(given)) = value else {
        invalid_type(run, "object", value);
        return None;
    };
    let mark = run.mark();
    let mut members = Members {
        run,
        given,
        read: Map::new(),
        known: Vec::new(),
    };
    rules(&mut members);
    let Members {
        run, read, known, ..
    } = members;
    let unknown: Vec<&str> = given
        .keys()
        .map(String::as_str)
        .filter(|key| !known.contains(key))
        .collect();
    if !unknown.is_empty() {
        let plural = if unknown.len() > 1 { "s" } else { "" };
        let message = format!("Unrecognized key{plural}: {}", quoted(&unknown, ", "));
        run.issue("unrecognized_keys", message, true);
    }
    if !run.aborted_since(mark) {
        refine(run, &read);
    }
    Some(Value::Object(read))
}

fn nothing(_: &mut Run, _: &Map<String, Value>) {}

fn known_template(value: &str) -> bool {
    let stripped = PLACEHOLDER.replace_all(value, |found: &regex::Captures<'_>| {
        let field = found.get(1).map_or("", |one| one.as_str());
        if TEMPLATE_FIELDS.contains(&field) {
            return String::new();
        }
        "{{".to_owned()
    });
    !stripped.contains("{{") && !stripped.contains("}}")
}

fn template(run: &mut Run, value: Option<&Value>, max: usize) -> Option<Value> {
    let read = text(run, value, max)?;
    if !read.as_str().is_some_and(known_template) {
        run.custom(sentences::TEMPLATE_FIELDS);
    }
    Some(read)
}

fn entry_template(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let read = template(run, value, 600)?;
    if read.as_str().is_some_and(|one| BULLET.is_match(one)) {
        run.custom(sentences::BULLET);
    }
    Some(read)
}

fn filled_with(value: &str, stand: &str) -> String {
    let filled = URL_PLACEHOLDER.replace_all(value, |found: &regex::Captures<'_>| {
        let field = found.get(1).map_or("", |one| one.as_str());
        if TEMPLATE_FIELDS.contains(&field) {
            return stand.to_owned();
        }
        "{{".to_owned()
    });
    filled.into_owned()
}

/// Profile values enter a search address only URL-encoded and after its host, so a product name cannot change where it
/// points.
fn fills_search(value: &str) -> bool {
    let first = filled_with(value, "x");
    let places_a_field = first != value;
    let leftovers = first.contains("{{") || first.contains("}}");
    if !places_a_field || leftovers || utf16_units(characters::trim(&first)) > 2048 {
        return false;
    }
    let Some(one) = secure_address(characters::trim(&first)) else {
        return false;
    };
    let other = Url::parse(&filled_with(value, "y")).ok();
    other.is_some_and(|other| other.origin() == one.origin())
}

fn search_address(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let read = bounded(run, value, 0, 2048)?;
    if !read.as_str().is_some_and(fills_search) {
        run.custom(sentences::SEARCH_ADDRESS);
    }
    Some(read)
}

/// A result names the product by its repository or website, never by its name, which a results page repeats anyway.
fn names_identity(value: &str) -> bool {
    let identity = ["fullName", "owner", "repo", "websiteUrl", "repositoryUrl"];
    let used: Vec<regex::Captures<'_>> = PLACEHOLDER.captures_iter(value).collect();
    let plain = used.iter().all(|found| found.get(2).is_none());
    let named = used.iter().all(|found| {
        let field = found.get(1).map_or("", |one| one.as_str());
        identity.contains(&field)
    });
    !used.is_empty() && plain && named
}

fn search_match(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let read = template(run, value, 300)?;
    if !read.as_str().is_some_and(names_identity) {
        run.custom(sentences::SEARCH_MATCH);
    }
    Some(read)
}

fn site_of(address: &str) -> Option<String> {
    let parsed = Url::parse(address).ok()?;
    let host = parsed.host_str()?.to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    Some(host.to_owned())
}

/// Pinler reads listing pages only on the destination's site or one of its subdomains.
fn on_own_site(search: &str, site: &str) -> bool {
    let (Some(host), Some(own)) = (site_of(&filled_with(search, "x")), site_of(site)) else {
        return false;
    };
    host == own || host.ends_with(&format!(".{own}"))
}

fn repository(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    pattern(run, value, &REPOSITORY, REPOSITORY_SHOWN)
}

fn markdown_list(members: &mut Members<'_, '_>) {
    members.required("layout", &|run, value| {
        one_of(run, value, &["markdown-list"])
    });
    members.required("repository", &repository);
    members.required("file", &file_path);
    members.required("sections", &|run, value| {
        one_of(run, value, &["by-heading", "single"])
    });
    members.optional("section", &|run, value| text(run, value, 160));
    members.required("ordering", &|run, value| {
        one_of(run, value, &["alphabetical", "append"])
    });
}

fn file_per_entry(members: &mut Members<'_, '_>) {
    members.required("layout", &|run, value| {
        one_of(run, value, &["file-per-entry"])
    });
    members.required("repository", &repository);
    members.required("path", &|run, value| template(run, value, 200));
    members.required("content", &|run, value| template(run, value, 8000));
}

fn target(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let Some(Value::Object(given)) = value else {
        invalid_type(run, "object", value);
        return None;
    };
    match given.get("layout").and_then(Value::as_str) {
        Some("markdown-list") => strict(run, value, markdown_list, nothing),
        Some("file-per-entry") => strict(run, value, file_per_entry, nothing),
        _ => {
            let at = Value::from("layout");
            run.inside(at, |run| run.issue("invalid_union", "Invalid input", true));
            None
        }
    }
}

fn entry(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("template", &entry_template);
        members.required("summaryMaxLength", &|run, value| {
            integer(run, value, 20, Some(500))
        });
    };
    strict(run, value, rules, nothing)
}

fn pull_request(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("title", &|run, value| template(run, value, 160));
        members.optional("body", &|run, value| template(run, value, 4000));
        members.optional("openLimitPerAuthor", &|run, value| {
            integer(run, value, 1, Some(20))
        });
    };
    strict(run, value, rules, nothing)
}

fn issue(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("repository", &repository);
        members.required("title", &|run, value| template(run, value, 160));
        members.required("body", &|run, value| template(run, value, 4000));
        members.optional("form", &file_path);
    };
    strict(run, value, rules, nothing)
}

fn form_field(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("name", &|run, value| one_of(run, value, FORM_FIELDS));
        members.optional("min", &|run, value| integer(run, value, 0, None));
        members.optional("max", &|run, value| integer(run, value, 1, None));
    };
    let refine = |run: &mut Run, read: &Map<String, Value>| {
        if !read.contains_key("min") && !read.contains_key("max") {
            run.custom(sentences::FIELD_LIMIT);
        }
    };
    strict(run, value, rules, refine)
}

fn form(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("url", &https);
        members.optional("host", &|run, value| {
            limited_pattern(run, value, (&HOST, HOST_SHOWN), 253)
        });
        members.optional("botCheck", &boolean);
        members.optional("fields", &|run, value| {
            array(run, value, (1, usize::MAX), form_field)
        });
    };
    strict(run, value, rules, nothing)
}

fn agent_route(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("kind", &|run, value| {
            one_of(run, value, &["rest", "mcp", "skill"])
        });
        members.required("docs", &https);
        members.optional("url", &https);
        members.optional("auth", &|run, value| {
            let ways = ["none", "token", "oauth", "device-code", "api-key"];
            one_of(run, value, &ways)
        });
        members.optional("draftOnly", &boolean);
    };
    strict(run, value, rules, nothing)
}

fn operator(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("id", &|run, value| {
            limited_pattern(run, value, (&OPERATOR, OPERATOR_SHOWN), 80)
        });
        members.required("name", &|run, value| text(run, value, 160));
    };
    strict(run, value, rules, nothing)
}

fn sign_in(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("required", &boolean);
        members.optional("providers", &|run, value| {
            array(run, value, (1, SIGN_IN.len()), |run, one| {
                one_of(run, one, SIGN_IN)
            })
        });
    };
    strict(run, value, rules, nothing)
}

fn step(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("kind", &|run, value| one_of(run, value, &["vote", "karma"]));
        members.required("count", &|run, value| integer(run, value, 1, None));
    };
    strict(run, value, rules, nothing)
}

fn plan(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("name", &|run, value| text(run, value, 160));
        members.optional("price", &|run, value| number(run, value, Some(0.0)));
        members.optional("currency", &|run, value| {
            one_of(run, value, &["USD", "EUR", "GBP"])
        });
        members.optional("period", &|run, value| {
            one_of(run, value, &["once", "month", "quarter", "year"])
        });
        members.optional("from", &boolean);
        members.optional("linkKind", &|run, value| one_of(run, value, LINK_KINDS));
    };
    strict(run, value, rules, nothing)
}

fn backlink(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("required", &|run, value| {
            let asked = ["always", "free-route", "optional", "asked", "no"];
            one_of(run, value, &asked)
        });
        members.optional("kind", &|run, value| {
            one_of(run, value, &["badge", "link", "either"])
        });
        members.optional("where", &|run, value| {
            one_of(run, value, &["homepage", "footer", "any-page"])
        });
        members.optional("checkAfterDays", &|run, value| {
            integer(run, value, 1, Some(365))
        });
    };
    strict(run, value, rules, nothing)
}

fn launch(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("kind", &|run, value| one_of(run, value, &["date", "queue"]));
        members.optional("cohort", &|run, value| one_of(run, value, &["day", "week"]));
    };
    strict(run, value, rules, nothing)
}

fn search(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("url", &search_address);
        members.optional("match", &search_match);
    };
    strict(run, value, rules, nothing)
}

fn registry(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("api", &|run, value| one_of(run, value, &["mcp-registry"]));
    };
    strict(run, value, rules, nothing)
}

/// A boolean, or a text of at most 80 characters.
fn expected(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    match value {
        Some(Value::Bool(flag)) => Some(Value::Bool(*flag)),
        Some(Value::String(_)) => text(run, value, 80),
        _ => {
            run.issue("invalid_union", "Invalid input", true);
            None
        }
    }
}

fn rule(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("fact", &|run, value| one_of(run, value, FACTS));
        members.optional("route", &|run, value| one_of(run, value, &["free", "paid"]));
        members.optional("min", &|run, value| number(run, value, None));
        members.optional("max", &|run, value| number(run, value, None));
        members.optional("present", &boolean);
        members.optional("equals", &expected);
        members.required("reason", &|run, value| text(run, value, 240));
    };
    let refine = |run: &mut Run, read: &Map<String, Value>| {
        let compares = ["min", "max", "present", "equals"];
        if !compares.iter().any(|key| read.contains_key(*key)) {
            run.custom(sentences::RULE_COMPARES);
        }
    };
    strict(run, value, rules, refine)
}

fn requirement(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("destination", &|run, value| bounded(run, value, 3, 170));
        members.required("state", &|run, value| {
            one_of(run, value, &["sent", "accepted", "listed"])
        });
    };
    strict(run, value, rules, nothing)
}

fn policy(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("generatedText", &|run, value| {
            one_of(run, value, &["allowed", "disclose", "forbidden"])
        });
        members.optional("rulesUrl", &https);
        members.defaulted("checklist", Value::Array(Vec::new()), &|run, value| {
            array(run, value, (0, 12), |run, one| text(run, one, 240))
        });
    };
    strict(run, value, rules, nothing)
}

fn throughput(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("mergedPullRequests90d", &|run, value| {
            integer(run, value, 0, None)
        });
        members.optional("openPullRequests", &|run, value| {
            integer(run, value, 0, None)
        });
        members.required("measuredAt", &day);
    };
    strict(run, value, rules, nothing)
}

fn review(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let rules = |members: &mut Members<'_, '_>| {
        members.required("days", &|run, value| integer(run, value, 0, Some(365)));
        members.optional("unit", &|run, value| {
            one_of(run, value, &["days", "business-days"])
        });
        members.required("source", &https);
        members.required("readAt", &day);
    };
    strict(run, value, rules, nothing)
}

fn nullable_day(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    if let Some(Value::Null) = value {
        return Some(Value::Null);
    }
    day(run, value)
}

#[expect(
    clippy::float_cmp,
    reason = "the schema takes the number 1 exactly, as the old one did"
)]
fn schema_version(run: &mut Run, value: Option<&Value>) -> Option<Value> {
    let one = value
        .and_then(Value::as_f64)
        .is_some_and(|number| number == 1.0);
    if one {
        return Some(Value::from(1));
    }
    run.issue("invalid_value", "Invalid input: expected 1", true);
    None
}

fn listing(members: &mut Members<'_, '_>) {
    members.required("schemaVersion", &schema_version);
    members.required("id", &|run, value| pattern(run, value, &ID, ID_SHOWN));
    members.required("revision", &positive);
    members.required("kind", &|run, value| one_of(run, value, DESTINATION_KINDS));
    members.required("name", &|run, value| text(run, value, 160));
    members.required("url", &https);
    members.optional("description", &|run, value| text(run, value, 480));
    members.required("topics", &|run, value| {
        array(run, value, (1, 12), |run, one| text(run, one, 60))
    });
    members.required("accepts", &|run, value| {
        array(run, value, (1, usize::MAX), |run, one| {
            one_of(run, one, PRODUCT_KINDS)
        })
    });
    members.optional("operator", &operator);
    members.required("method", &|run, value| one_of(run, value, METHODS));
    members.required("automation", &|run, value| one_of(run, value, AUTOMATION));
}

fn routes(members: &mut Members<'_, '_>) {
    members.optional("target", &target);
    members.optional("entry", &entry);
    members.optional("pullRequest", &pull_request);
    members.optional("issue", &issue);
    members.optional("form", &form);
    members.optional("agents", &|run, value| {
        array(run, value, (1, usize::MAX), agent_route)
    });
    members.optional("signIn", &sign_in);
    members.optional("steps", &|run, value| {
        array(run, value, (1, usize::MAX), step)
    });
    members.optional("plans", &|run, value| {
        array(run, value, (1, usize::MAX), plan)
    });
    members.optional("linkKind", &|run, value| one_of(run, value, LINK_KINDS));
    members.optional("backlink", &backlink);
    members.optional("launch", &launch);
    members.optional("search", &search);
    members.optional("registry", &registry);
}

fn rules_and_review(members: &mut Members<'_, '_>) {
    members.defaulted("eligibility", Value::Array(Vec::new()), &|run, value| {
        array(run, value, (0, 12), rule)
    });
    members.defaulted("requires", Value::Array(Vec::new()), &|run, value| {
        array(run, value, (0, 6), requirement)
    });
    members.required("policy", &policy);
    members.optional("throughput", &throughput);
    members.defaulted("cost", Value::from("free"), &|run, value| {
        one_of(run, value, &["free", "freemium", "paid", "unknown"])
    });
    members.optional("review", &review);
    members.required("verifiedAt", &nullable_day);
    members.defaulted("staleAfterDays", Value::from(60), &|run, value| {
        integer(run, value, 7, Some(365))
    });
}

fn playbook_members(members: &mut Members<'_, '_>) {
    listing(members);
    routes(members);
    rules_and_review(members);
}

fn word<'a>(read: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    read.get(key).and_then(Value::as_str)
}

fn has(read: &Map<String, Value>, key: &str) -> bool {
    read.get(key).is_some_and(|value| !value.is_null())
}

fn filled(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_str)
        .is_some_and(|one| !one.is_empty())
}

/// The rules across fields, on the playbook as it was read.
fn across(run: &mut Run, read: &Map<String, Value>) {
    let method = word(read, "method").unwrap_or_default();
    if method == "github-pull-request" {
        pull_request_parts(run, read);
    }
    let needs = [
        ("github-issue", "issue", sentences::ISSUE),
        ("web-form", "form", sentences::FORM),
        ("registry-api", "registry", sentences::REGISTRY),
        ("agent-api", "agents", sentences::AGENTS),
    ];
    for (route, key, sentence) in needs {
        if method == route && !has(read, key) {
            run.custom(sentence);
        }
    }
    let search = read.get("search").and_then(|one| one.get("url"));
    let site = word(read, "url").unwrap_or_default();
    if search
        .and_then(Value::as_str)
        .is_some_and(|search| !on_own_site(search, site))
    {
        run.custom(sentences::OWN_SITE);
    }
    automatic(run, read, method);
    github_id(run, read);
}

fn pull_request_parts(run: &mut Run, read: &Map<String, Value>) {
    if !has(read, "target") || !has(read, "pullRequest") {
        run.custom(sentences::PULL_REQUEST);
    }
    let target = read.get("target");
    let member = |key: &str| target.and_then(|one| one.get(key));
    if member("layout").and_then(Value::as_str) != Some("markdown-list") {
        return;
    }
    if !has(read, "entry") {
        run.custom(sentences::LIST_ENTRY);
    }
    let single = member("sections").and_then(Value::as_str) == Some("single");
    if single && !filled(member("section")) {
        run.custom(sentences::SINGLE_SECTION);
    }
}

fn automatic(run: &mut Run, read: &Map<String, Value>, method: &str) {
    if word(read, "automation") != Some("automatic") {
        return;
    }
    let machine_route = method == "github-pull-request" || method == "registry-api";
    if !machine_route {
        run.custom(sentences::AUTOMATIC_ROUTE);
    }
    if !filled(read.get("verifiedAt")) {
        run.custom(sentences::AUTOMATIC_UNVERIFIED);
    }
    let policy = read.get("policy").and_then(|one| one.get("generatedText"));
    if policy.and_then(Value::as_str) == Some("forbidden") {
        run.custom(sentences::AUTOMATIC_FORBIDDEN);
    }
}

fn github_id(run: &mut Run, read: &Map<String, Value>) {
    let id = word(read, "id").unwrap_or_default();
    let Some(named) = GITHUB_ID.captures(id).and_then(|found| found.get(1)) else {
        return;
    };
    let repository = ["target", "issue"].into_iter().find_map(|key| {
        let part = read.get(key)?;
        part.get("repository").and_then(Value::as_str)
    });
    let Some(repository) = repository else {
        return;
    };
    if named.as_str() != repository.to_lowercase() {
        run.custom(sentences::GITHUB_ID);
    }
}

/// Reads a playbook file as the rules allow it, with its texts trimmed and its defaults filled in.
///
/// # Errors
///
/// Every issue, in the order the old reader gave them.
pub fn parse_playbook(value: &Value) -> Result<Value, Vec<Issue>> {
    let mut run = Run::default();
    let read = strict(&mut run, Some(value), playbook_members, across);
    match read {
        Some(read) if run.issues.is_empty() => Ok(read),
        _ => Err(run.issues),
    }
}

/// Reads a playbook file.
///
/// # Errors
///
/// Every issue, each with its field.
pub fn read_playbook(value: &Value) -> Result<Playbook, Vec<Issue>> {
    let read = parse_playbook(value)?;
    serde_json::from_value(read).map_err(|error| {
        vec![Issue {
            path: Vec::new(),
            code: "custom".to_owned(),
            message: error.to_string(),
            aborts: true,
        }]
    })
}
