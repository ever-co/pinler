// SPDX-License-Identifier: Apache-2.0
//! Reads a robots file line by line and lists every problem with its line.

use ever_pinler_stable_json::number;
use ever_pinler_text_rules::characters::trim;
use serde::{Serialize, Serializer};
use url::Url;

/// Crawlers read only the first 500 KiB.
const MOST_BYTES: usize = 500 * 1024;
/// A field further away than this from every known one is no misspelling.
const LONGEST_DISTANCE: usize = 2;

/// Whether a rule opens or closes a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleType {
    /// `Allow`
    Allow,
    /// `Disallow`
    Disallow,
}

impl RuleType {
    /// The field as a file writes it.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Allow => "Allow",
            Self::Disallow => "Disallow",
        }
    }
}

/// One rule of a group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rule {
    /// Whether it opens or closes the path.
    #[serde(rename = "type")]
    pub kind: RuleType,
    /// The pattern as it was written.
    pub path: String,
    /// The line it stands in, counted from 1.
    pub line: usize,
}

/// The rules some crawlers share.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// The crawlers, as they were written.
    pub user_agents: Vec<String>,
    /// The rules, in their order.
    pub rules: Vec<Rule>,
    /// The line the group begins with, counted from 1.
    pub line: usize,
    /// The seconds the file asks these crawlers to wait.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "seconds")]
    pub crawl_delay: Option<f64>,
}

/// How bad a problem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Crawlers cannot use the line.
    Error,
    /// Crawlers ignore the line or read it differently.
    Warning,
}

/// One problem of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    /// The line, counted from 1.
    pub line: usize,
    /// How bad it is.
    pub severity: Severity,
    /// What to do about it.
    pub message: String,
}

/// One sitemap a file names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SitemapLine {
    /// The address as it was written.
    pub url: String,
    /// The line, counted from 1.
    pub line: usize,
}

/// What a file says.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Parsed {
    /// The groups, in the order of the file.
    pub groups: Vec<Group>,
    /// The sitemaps it names.
    pub sitemaps: Vec<SitemapLine>,
    /// Its problems.
    pub issues: Vec<Issue>,
}

/// Seconds are written as a whole number when they are one.
#[expect(clippy::ref_option, reason = "serde hands the member over like this")]
fn seconds<S: Serializer>(seconds: &Option<f64>, serializer: S) -> Result<S::Ok, S::Error> {
    seconds.map(number).serialize(serializer)
}

/// Reads a robots file and lists every problem found, with its line.
#[must_use]
pub fn parse(text: &str) -> Parsed {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut reader = Reader::default();
    let mut bytes_read = 0;
    for (index, line) in Lines(Some(text)).enumerate() {
        let number = index + 1;
        let line_end = bytes_read + line.text.len();
        // A line that crosses the limit and every line after it are ignored.
        if line_end > MOST_BYTES {
            reader.warn(
                number,
                "The file is over 500 KiB. Crawlers stop reading here and ignore the rest. Shorten the file.",
            );
            break;
        }
        bytes_read = line_end + line.end_bytes;
        reader.read(line.text, number);
    }
    reader.parsed
}

struct Line<'a> {
    text: &'a str,
    /// The bytes of its line end: two for `\r\n`, none at the end of the file.
    end_bytes: usize,
}

struct Lines<'a>(Option<&'a str>);

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;

    fn next(&mut self) -> Option<Line<'a>> {
        let rest = self.0?;
        let Some(end) = rest.find(['\r', '\n']) else {
            self.0 = None;
            return Some(Line {
                text: rest,
                end_bytes: 0,
            });
        };
        let end_bytes = if rest[end..].starts_with("\r\n") {
            2
        } else {
            1
        };
        self.0 = Some(&rest[end + end_bytes..]);
        Some(Line {
            text: &rest[..end],
            end_bytes,
        })
    }
}

#[derive(Default)]
struct Reader {
    parsed: Parsed,
    /// Whether the next `User-agent` line joins the last group.
    collects_agents: bool,
}

impl Reader {
    fn read(&mut self, line: &str, number: usize) {
        let content = trim(line.split('#').next().unwrap_or_default());
        if content.is_empty() {
            return;
        }
        let Some((field, value)) = content.split_once(':') else {
            self.fail(
                number,
                "This line has no colon. Write it as Field: value, like Disallow: /private/.",
            );
            return;
        };
        let field = trim(field).to_lowercase();
        let value = trim(value);
        // RFC 9309: User-agent lines share one group until its first Allow or Disallow line. Sitemap, Crawl-delay and
        // unknown lines between them do not start a new group.
        match field.as_str() {
            "user-agent" => self.user_agent(value, number),
            "allow" => self.rule(RuleType::Allow, value, number),
            "disallow" => self.rule(RuleType::Disallow, value, number),
            "sitemap" => self.sitemap(value, number),
            "crawl-delay" => self.crawl_delay(value, number),
            _ => self.other_field(&field, number),
        }
    }

    fn fail(&mut self, line: usize, message: &str) {
        self.add(line, Severity::Error, message.to_owned());
    }

    fn warn(&mut self, line: usize, message: &str) {
        self.add(line, Severity::Warning, message.to_owned());
    }

    fn add(&mut self, line: usize, severity: Severity, message: String) {
        self.parsed.issues.push(Issue {
            line,
            severity,
            message,
        });
    }

    fn user_agent(&mut self, value: &str, line: usize) {
        if value.is_empty() {
            self.fail(
                line,
                "User-agent needs a crawler name. Use * to match every crawler.",
            );
            return;
        }
        self.check_name(value, line);
        let open = self.parsed.groups.last_mut();
        if let Some(group) = open.filter(|_| self.collects_agents) {
            group.user_agents.push(value.to_owned());
            return;
        }
        self.parsed.groups.push(Group {
            user_agents: vec![value.to_owned()],
            rules: Vec::new(),
            line,
            crawl_delay: None,
        });
        self.collects_agents = true;
    }

    fn check_name(&mut self, value: &str, line: usize) {
        let token = product_token(value);
        if is_every_crawler(value) || token == value {
            return;
        }
        if token.is_empty() {
            self.warn(
                line,
                "Crawlers cannot read this name. Use only letters, hyphens and underscores.",
            );
            return;
        }
        let message = format!(
            "Crawlers read this name as \"{token}\". Use only letters, hyphens and underscores."
        );
        self.add(line, Severity::Warning, message);
    }

    fn rule(&mut self, kind: RuleType, value: &str, line: usize) {
        self.collects_agents = false;
        if self.parsed.groups.is_empty() {
            let label = kind.label();
            let message = format!(
                "{label} comes before any User-agent line, so crawlers ignore it. Add a User-agent line above it."
            );
            self.add(line, Severity::Error, message);
            return;
        }
        // An empty value matches nothing: "Disallow:" with no path allows everything.
        if value.is_empty() {
            return;
        }
        if !value.starts_with(['/', '*']) {
            self.warn(
                line,
                "Start the path with / or *. Without it, crawlers may never match this rule.",
            );
        }
        if let Some(group) = self.parsed.groups.last_mut() {
            group.rules.push(Rule {
                kind,
                path: value.to_owned(),
                line,
            });
        }
    }

    fn sitemap(&mut self, value: &str, line: usize) {
        if !is_web_address(value) {
            self.fail(
                line,
                "Sitemap needs a full URL, like https://example.com/sitemap.xml.",
            );
            return;
        }
        self.parsed.sitemaps.push(SitemapLine {
            url: value.to_owned(),
            line,
        });
    }

    fn crawl_delay(&mut self, value: &str, line: usize) {
        let Some(group) = self.parsed.groups.last_mut() else {
            self.warn(
                line,
                "Crawl-delay comes before any User-agent line, so crawlers ignore it. Move it into a group.",
            );
            return;
        };
        match plain_number(value) {
            Some(seconds) => group.crawl_delay = Some(seconds),
            None => self.fail(line, "Crawl-delay must be a number of seconds, like 10."),
        }
    }

    fn other_field(&mut self, field: &str, line: usize) {
        match field {
            "host" => {
                self.warn(
                    line,
                    "Major crawlers ignore Host. Set your main domain with redirects and canonical links instead.",
                );
                return;
            }
            "noindex" => {
                self.warn(
                    line,
                    "Major crawlers ignore Noindex in robots.txt. Use a noindex meta tag or an X-Robots-Tag header instead.",
                );
                return;
            }
            _ => {}
        }
        match nearest_field(field) {
            Some(label) => self.warn(line, &format!("Unknown field. Did you mean {label}?")),
            None => self.warn(line, "Unknown field. Crawlers ignore this line."),
        }
    }
}

/// The part of a name a crawler compares with its own.
pub(crate) fn product_token(value: &str) -> &str {
    let value = trim(value);
    let is_part = |sign: char| sign.is_ascii_alphabetic() || matches!(sign, '_' | '-');
    let end = value.find(|sign| !is_part(sign)).unwrap_or(value.len());
    &value[..end]
}

pub(crate) fn is_every_crawler(value: &str) -> bool {
    trim(value) == "*"
}

fn is_web_address(value: &str) -> bool {
    Url::parse(value).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

/// Digits with at most one point between them.
fn plain_number(value: &str) -> Option<f64> {
    let are_digits =
        |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let (whole, fraction) = value.split_once('.').unwrap_or((value, "0"));
    if !are_digits(whole) || !are_digits(fraction) {
        return None;
    }
    value.parse().ok()
}

/// The known field a misspelt one is nearest to.
fn nearest_field(field: &str) -> Option<&'static str> {
    const KNOWN: [&str; 5] = ["User-agent", "Allow", "Disallow", "Sitemap", "Crawl-delay"];
    let units: Vec<u16> = field.encode_utf16().collect();
    let mut best = None;
    let mut best_distance = LONGEST_DISTANCE + 1;
    for label in KNOWN {
        let known: Vec<u16> = label.to_ascii_lowercase().encode_utf16().collect();
        let distance = edit_distance(&units, &known);
        if distance < best_distance {
            best = Some(label);
            best_distance = distance;
        }
    }
    best
}

/// How many signs must be added, dropped or changed to make one text of the other.
fn edit_distance(from: &[u16], to: &[u16]) -> usize {
    let mut previous: Vec<usize> = (0..=to.len()).collect();
    for (row, own) in from.iter().enumerate() {
        let mut current = vec![row + 1];
        for (column, other) in to.iter().enumerate() {
            let changed = previous[column] + usize::from(own != other);
            let added = current[column] + 1;
            let dropped = previous[column + 1] + 1;
            current.push(changed.min(added).min(dropped));
        }
        previous = current;
    }
    previous[to.len()]
}
