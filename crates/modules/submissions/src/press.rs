// SPDX-License-Identifier: Apache-2.0
//! The rules of a press release, as the old server kept them: how quotes are read, what an editor would miss, the hash
//! an approval binds, and the three ways the release is written out.

use std::fmt::Write as _;
use std::sync::LazyLock;

use ever_pinler_text_rules::characters::{is_space, trim};
use ever_pinler_text_rules::length::utf16_units;
use ever_pinler_text_rules::limits::press_release::{QUOTE_TEXT, ROLE, SPEAKER};
use ever_pinler_text_rules::passages::quoted_passages;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use time::Date;
use time::format_description::well_known::Iso8601;

/// What a release announces.
pub(crate) const KINDS: [&str; 7] = [
    "launch",
    "version",
    "milestone",
    "partnership",
    "funding",
    "event",
    "other",
];
/// The ways a release is written out.
pub(crate) const FORMATS: [&str; 3] = ["markdown", "html", "text"];
/// The longest headline outlets print whole.
const HEADLINE_LENGTH: usize = 120;
/// The length of text most outlets expect, in words.
const BODY_WORDS: (usize, usize) = (200, 800);
/// Editors ask for proof of these before they print them.
const PROVEN_KINDS: [&str; 2] = ["partnership", "funding"];

/// A space or a line end as the old server's patterns knew them: the byte order mark is one, U+0085 is not.
const SPACE: &str = r"[\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}]";

/// The words of a claim an editor checks: "the first", "world-class" and the like, in any case of ASCII letters.
static BIG_CLAIM: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let claims = [
        format!("(?i-u:the){SPACE}+(?i-u:first|best|leading|largest|fastest|only)"),
        format!("(?i-u:world)(?:'|\u{2019})?(?i-u:s){SPACE}+(?i-u:\\w)+"),
        "(?i-u:world)[- ](?i-u:class)".to_owned(),
        "(?i-u:industry)[- ](?i-u:leading)".to_owned(),
        "(?i-u:revolutionary|groundbreaking|unrivall?ed)".to_owned(),
    ];
    let claim = format!("(?-u:\\b)(?:{})(?-u:\\b)", claims.join("|"));
    Regex::new(&claim).ok()
});

/// A blank line, which starts a new paragraph.
static PARAGRAPH_BREAK: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(&format!("\\n{SPACE}*\\n")).ok());

/// The start of a line that Markdown would read as a heading or a list item, with the space after it.
static MARKDOWN_LINE_START: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let start = format!("(?mR)^({SPACE}*)([#+-]|[0-9]+\\.)({SPACE})");
    Regex::new(&start).ok()
});

/// One quote of a release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Quote {
    pub(crate) text: String,
    pub(crate) speaker: String,
    pub(crate) role: String,
    /// The person says the speaker agreed to these exact words.
    pub(crate) confirmed: bool,
}

/// Everything a release says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Content {
    pub(crate) kind: String,
    pub(crate) headline: String,
    pub(crate) subheading: Option<String>,
    pub(crate) city: String,
    /// The day on the date line, as YYYY-MM-DD.
    pub(crate) release_date: Option<String>,
    pub(crate) body: String,
    pub(crate) quotes: Vec<Quote>,
    /// Pages that back the announcement. They are for the editor and stay out of the text.
    pub(crate) evidence: Vec<String>,
    pub(crate) about: String,
    pub(crate) contact_name: String,
    pub(crate) contact_email: Option<String>,
}

/// Whether a check holds the approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Severity {
    Blocking,
    Warning,
}

/// One thing an editor would miss.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Check {
    pub(crate) code: String,
    pub(crate) severity: Severity,
    pub(crate) message: String,
}

fn blocking(code: &str, message: String) -> Check {
    Check {
        code: code.to_owned(),
        severity: Severity::Blocking,
        message,
    }
}

fn warning(code: &str, message: String) -> Check {
    Check {
        code: code.to_owned(),
        severity: Severity::Warning,
        message,
    }
}

/// A text without its outer spaces, when it is a text of at most `most` characters as the old server counted them.
fn short_text(value: Option<&Value>, most: usize) -> Option<String> {
    let text = trim(value?.as_str()?);
    (utf16_units(text) <= most).then(|| text.to_owned())
}

/// The quotes of a request. A quote may still miss its speaker while the release is a draft; the checks hold the
/// approval until it has one.
pub(crate) fn press_quotes(items: &[Value]) -> Result<Vec<Quote>, String> {
    let empty = Value::String(String::new());
    let mut quotes = Vec::new();
    for item in items {
        let text = short_text(item.get("text"), QUOTE_TEXT).filter(|text| !text.is_empty());
        let Some(text) = text else {
            return Err(format!(
                "Give each quote a text of up to {QUOTE_TEXT} characters."
            ));
        };
        let given = |name: &str| {
            item.get(name)
                .filter(|value| !value.is_null())
                .unwrap_or(&empty)
        };
        let speaker = short_text(Some(given("speaker")), SPEAKER);
        let role = short_text(Some(given("role")), ROLE);
        let (Some(speaker), Some(role)) = (speaker, role) else {
            return Err(format!(
                "Keep a speaker under {SPEAKER} characters and a role under {ROLE}."
            ));
        };
        let confirmed = item.get("confirmed") == Some(&Value::Bool(true));
        quotes.push(Quote {
            text,
            speaker,
            role,
            confirmed,
        });
    }
    Ok(quotes)
}

fn word_count(text: &str) -> usize {
    text.split(is_space).filter(|word| !word.is_empty()).count()
}

fn headline_checks(headline: &str) -> Vec<Check> {
    let length = utf16_units(trim(headline));
    if length == 0 {
        return vec![blocking("missing-headline", "Write a headline.".to_owned())];
    }
    if length <= HEADLINE_LENGTH {
        return Vec::new();
    }
    let message = format!(
        "The headline has {length} characters. Keep it to {HEADLINE_LENGTH}, since outlets cut longer ones."
    );
    vec![blocking("long-headline", message)]
}

fn dateline_checks(content: &Content) -> Vec<Check> {
    let mut missing = Vec::new();
    if trim(&content.city).is_empty() {
        missing.push("the city");
    }
    if content.release_date.as_deref().is_none_or(str::is_empty) {
        missing.push("the release date");
    }
    if missing.is_empty() {
        return Vec::new();
    }
    let message = format!("Add {}. A release opens with both.", missing.join(" and "));
    vec![blocking("missing-dateline", message)]
}

fn body_checks(body: &str) -> Vec<Check> {
    let count = word_count(body);
    if count == 0 {
        return vec![blocking(
            "missing-body",
            "Write the announcement.".to_owned(),
        )];
    }
    let mut checks = Vec::new();
    if let Some(loose) = quoted_passages(body).first() {
        let message = format!(
            "The text quotes \"{loose}\" without saying who said it. Move it to Quotes and name the speaker."
        );
        checks.push(blocking("quote-in-body", message));
    }
    let (fewest, most) = BODY_WORDS;
    if !(fewest..=most).contains(&count) {
        let message =
            format!("The text has {count} words. Most outlets expect {fewest} to {most}.");
        checks.push(warning("body-length", message));
    }
    checks
}

fn quote_checks(quotes: &[Quote]) -> Vec<Check> {
    let mut checks = Vec::new();
    for quote in quotes {
        let named = !trim(&quote.speaker).is_empty() && !trim(&quote.role).is_empty();
        if !named {
            let message = format!("Say who said \"{}\", with their name and role.", quote.text);
            checks.push(blocking("quote-without-speaker", message));
            continue;
        }
        if !quote.confirmed {
            let message = format!(
                "Confirm that {} agreed to be quoted with these words.",
                quote.speaker
            );
            checks.push(blocking("quote-not-confirmed", message));
        }
    }
    checks
}

fn closing_checks(content: &Content) -> Vec<Check> {
    let mut checks = Vec::new();
    if trim(&content.about).is_empty() {
        let message = "Add the paragraph about your product or company that closes the release.";
        checks.push(blocking("missing-about", message.to_owned()));
    }
    let has_email = content
        .contact_email
        .as_deref()
        .is_some_and(|email| !email.is_empty());
    let reachable = !trim(&content.contact_name).is_empty() && has_email;
    if !reachable {
        let message = "Add a press contact with a name and an e-mail address.";
        checks.push(blocking("missing-contact", message.to_owned()));
    }
    checks
}

fn evidence_checks(content: &Content) -> Vec<Check> {
    if !content.evidence.is_empty() {
        return Vec::new();
    }
    if PROVEN_KINDS.contains(&content.kind.as_str()) {
        let message = format!(
            "Add a page that confirms the {}. Outlets ask for proof of one.",
            content.kind
        );
        return vec![blocking("missing-evidence", message)];
    }
    let said = format!("{}\n{}", content.headline, content.body);
    let claim = BIG_CLAIM.as_ref().and_then(|claim| claim.find(&said));
    let Some(claim) = claim else {
        return Vec::new();
    };
    let message = format!(
        "The release says \"{}\". Add a page that supports it or take it out.",
        claim.as_str()
    );
    vec![warning("unsupported-claim", message)]
}

/// What an editor would miss. Blocking checks come first and hold the approval; warnings are shown and left to the
/// person.
pub(crate) fn checks(content: &Content) -> Vec<Check> {
    let all = [
        headline_checks(&content.headline),
        dateline_checks(content),
        body_checks(&content.body),
        quote_checks(&content.quotes),
        closing_checks(content),
        evidence_checks(content),
    ];
    let all: Vec<Check> = all.into_iter().flatten().collect();
    let (holding, advice): (Vec<Check>, Vec<Check>) = all
        .into_iter()
        .partition(|check| check.severity == Severity::Blocking);
    holding.into_iter().chain(advice).collect()
}

/// The checks that hold the approval.
pub(crate) fn blocking_checks(checks: Vec<Check>) -> Vec<Check> {
    let holding = checks.into_iter();
    holding
        .filter(|check| check.severity == Severity::Blocking)
        .collect()
}

/// The hash an approval binds, so any change to the release needs a new one. The same bytes as the old server's.
pub(crate) fn content_hash(content: &Content) -> String {
    let quotes: Vec<Value> = content
        .quotes
        .iter()
        .map(|quote| json!([quote.text, quote.speaker, quote.role, quote.confirmed]))
        .collect();
    let fields = json!([
        content.kind,
        content.headline,
        content.subheading,
        content.city,
        content.release_date,
        content.body,
        quotes,
        content.evidence,
        content.about,
        content.contact_name,
        content.contact_email,
    ]);
    let digest = Sha256::digest(fields.to_string().as_bytes());
    digest.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// A day as the date line writes it: December 15, 2026.
fn long_date(day: &str) -> Option<String> {
    let date = Date::parse(day, &Iso8601::DATE).ok()?;
    Some(format!("{} {}, {}", date.month(), date.day(), date.year()))
}

fn dateline(content: &Content) -> String {
    let mut parts = Vec::new();
    let city = trim(&content.city);
    if !city.is_empty() {
        parts.push(city.to_uppercase());
    }
    let day = content
        .release_date
        .as_deref()
        .filter(|day| !day.is_empty());
    if let Some(day) = day.and_then(long_date) {
        parts.push(day);
    }
    parts.join(", ")
}

fn attribution(quote: &Quote) -> String {
    let parts = [trim(&quote.speaker), trim(&quote.role)];
    let given: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    given.join(", ")
}

/// The parts every export writes, in order.
struct Parts {
    headline: String,
    subheading: Option<String>,
    paragraphs: Vec<String>,
    about: String,
    contact: String,
}

fn joined(parts: &[&str], between: &str) -> String {
    let given: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|part| !part.is_empty())
        .collect();
    given.join(between)
}

fn paragraphs_of(body: &str) -> Vec<String> {
    let body = trim(body);
    let Some(breaks) = PARAGRAPH_BREAK.as_ref() else {
        return vec![body.to_owned()];
    };
    breaks
        .split(body)
        .map(|paragraph| trim(paragraph).to_owned())
        .collect()
}

fn parts(content: &Content) -> Parts {
    let mut written = paragraphs_of(&content.body).into_iter();
    let opening = written.next().unwrap_or_default();
    let lead = joined(&[&dateline(content), &opening], ": ");
    let quotes = content
        .quotes
        .iter()
        .map(|quote| format!("\"{}\" ({})", trim(&quote.text), attribution(quote)));
    let email = content.contact_email.as_deref().unwrap_or_default();
    let contact = joined(&[trim(&content.contact_name), email], ", ");
    let subheading = content.subheading.as_deref().map(trim);
    let paragraphs = [lead].into_iter().chain(written).chain(quotes);
    Parts {
        headline: trim(&content.headline).to_owned(),
        subheading: subheading
            .filter(|text| !text.is_empty())
            .map(str::to_owned),
        paragraphs: paragraphs
            .filter(|paragraph| !paragraph.is_empty())
            .collect(),
        about: trim(&content.about).to_owned(),
        contact,
    }
}

/// The release as plain text.
pub(crate) fn text(content: &Content) -> String {
    let release = parts(content);
    let mut blocks = vec![release.headline];
    blocks.extend(release.subheading);
    blocks.extend(release.paragraphs);
    if !release.about.is_empty() {
        blocks.push(format!("About\n{}", release.about));
    }
    if !release.contact.is_empty() {
        blocks.push(format!("Press contact\n{}", release.contact));
    }
    let given: Vec<String> = blocks
        .into_iter()
        .filter(|block| !block.is_empty())
        .collect();
    given.join("\n\n") + "\n"
}

/// The person's own words, with the characters Markdown would read as formatting kept as they are.
fn markdown_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if matches!(character, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    let Some(starts) = MARKDOWN_LINE_START.as_ref() else {
        return escaped;
    };
    starts.replace_all(&escaped, "$1\\$2$3").into_owned()
}

/// The release as Markdown.
pub(crate) fn markdown(content: &Content) -> String {
    let release = parts(content);
    let mut blocks = vec![format!("# {}", markdown_text(&release.headline))];
    if let Some(subheading) = &release.subheading {
        blocks.push(format!("*{}*", markdown_text(subheading)));
    }
    blocks.extend(
        release
            .paragraphs
            .iter()
            .map(|paragraph| markdown_text(paragraph)),
    );
    if !release.about.is_empty() {
        blocks.push("## About".to_owned());
        blocks.push(markdown_text(&release.about));
    }
    if !release.contact.is_empty() {
        blocks.push("## Press contact".to_owned());
        blocks.push(markdown_text(&release.contact));
    }
    blocks.join("\n\n") + "\n"
}

fn html_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn html_paragraph(text: &str) -> String {
    format!("<p>{}</p>", html_text(text).replace('\n', "<br>"))
}

/// The release as HTML.
pub(crate) fn html(content: &Content) -> String {
    let release = parts(content);
    let mut lines = vec![format!("<h1>{}</h1>", html_text(&release.headline))];
    if let Some(subheading) = &release.subheading {
        lines.push(format!("<p><em>{}</em></p>", html_text(subheading)));
    }
    lines.extend(
        release
            .paragraphs
            .iter()
            .map(|paragraph| html_paragraph(paragraph)),
    );
    if !release.about.is_empty() {
        lines.push("<h2>About</h2>".to_owned());
        lines.push(html_paragraph(&release.about));
    }
    if !release.contact.is_empty() {
        lines.push("<h2>Press contact</h2>".to_owned());
        lines.push(html_paragraph(&release.contact));
    }
    lines.join("\n") + "\n"
}

/// The release written out in a format of `FORMATS`.
pub(crate) fn written(content: &Content, format: &str) -> String {
    match format {
        "html" => html(content),
        "text" => text(content),
        _ => markdown(content),
    }
}

#[cfg(test)]
mod golden {
    use ever_pinler_golden_cases::{GoldenError, cases, check_refusals};
    use serde::Serialize;
    use serde_json::Value;

    use super::{
        Check, Content, blocking_checks, checks, content_hash, html, markdown, press_quotes, text,
    };

    /// The answer of the old reading of quotes.
    #[derive(Serialize)]
    struct ReadQuotes {
        quotes: Option<Vec<super::Quote>>,
        problem: Option<String>,
    }

    #[test]
    fn quotes_are_read_as_before() -> Result<(), GoldenError> {
        check_refusals(
            cases!("submissions/press-quotes"),
            |(items,): (Vec<Value>,)| {
                let read = match press_quotes(&items) {
                    Ok(quotes) => ReadQuotes {
                        quotes: Some(quotes),
                        problem: None,
                    },
                    Err(problem) => ReadQuotes {
                        quotes: None,
                        problem: Some(problem),
                    },
                };
                Ok::<_, &str>(read)
            },
        )
    }

    #[test]
    fn a_release_is_checked_as_before() -> Result<(), GoldenError> {
        check_refusals(
            cases!("submissions/press-release-checks"),
            |(content,): (Content,)| Ok::<_, &str>(checks(&content)),
        )
    }

    #[test]
    fn only_blocking_checks_hold_the_approval_as_before() -> Result<(), GoldenError> {
        let cases = cases!("submissions/blocking-press-release-checks");
        check_refusals(cases, |(found,): (Vec<Check>,)| {
            Ok::<_, &str>(blocking_checks(found))
        })
    }

    #[test]
    fn the_approval_binds_the_old_hash() -> Result<(), GoldenError> {
        check_refusals(
            cases!("submissions/press-release-hash"),
            |(content,): (Content,)| Ok::<_, &str>(content_hash(&content)),
        )
    }

    #[test]
    fn a_release_is_written_out_as_before() -> Result<(), GoldenError> {
        check_refusals(
            cases!("submissions/press-release-text"),
            |(content,): (Content,)| Ok::<_, &str>(text(&content)),
        )?;
        check_refusals(
            cases!("submissions/press-release-markdown"),
            |(content,): (Content,)| Ok::<_, &str>(markdown(&content)),
        )?;
        check_refusals(
            cases!("submissions/press-release-html"),
            |(content,): (Content,)| Ok::<_, &str>(html(&content)),
        )
    }
}
