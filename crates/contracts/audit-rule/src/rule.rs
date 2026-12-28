// SPDX-License-Identifier: Apache-2.0
//! A rule of a site audit, and the issues it finds.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

/// How much an issue matters.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Search engines or visitors cannot use the page as it is.
    Error,
    /// The page works, and is worse than it could be.
    Warning,
    /// Worth knowing, and often on purpose.
    Notice,
}

impl Severity {
    /// Its name in lower case.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Notice => "notice",
        }
    }
}

/// The part of a site a rule looks at. The screens list issues by these groups.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    /// Statuses, and pages that do not answer.
    Answers,
    /// Redirects.
    Redirects,
    /// What search engines may show: marks for crawlers and canonical addresses.
    Indexing,
    /// Titles.
    Titles,
    /// Descriptions.
    Descriptions,
    /// Headings.
    Headings,
    /// The text of pages.
    Content,
    /// Links between pages.
    Links,
    /// Images.
    Images,
    /// Pages in other languages.
    Languages,
    /// Sitemaps and the rules for crawlers.
    Sitemaps,
    /// Data for machines, and names for sharing.
    Data,
    /// Speed and size.
    Speed,
    /// Secure addresses and phones.
    Experience,
}

/// Whether a rule needs one page or all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    /// It looks at one page at a time.
    Page,
    /// It compares the pages of the whole site.
    Site,
}

/// A rule, as a person reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rule {
    /// Its id, in lower case with dashes, such as `title-missing`. It never changes.
    pub id: String,
    /// The part of the site it looks at.
    pub group: Group,
    /// How much what it finds matters.
    pub severity: Severity,
    /// Whether it needs one page or all of them.
    pub reach: Reach,
    /// What it finds, in one sentence.
    pub title: String,
    /// Why it matters.
    pub why: String,
    /// How to fix it.
    pub fix: String,
}

/// The rules of one plugin.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct RuleBook {
    /// The rules, each id once.
    pub rules: Vec<Rule>,
}

/// One problem a rule found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Issue {
    /// The id of the rule.
    pub rule: String,
    /// How much it matters: the severity of the rule.
    pub severity: Severity,
    /// The page it was found on.
    pub address: Url,
    /// What on the page, when it is one thing of many: a link, an image, a heading. It tells two issues of one rule
    /// on one page apart, so a crawl can say which one is new and which one was fixed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// What was found, in one or two sentences with the numbers.
    pub evidence: String,
    /// Other pages it concerns: the pages with the same title, the page a broken link leads to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<Url>,
}

/// The issues of one check.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Found {
    /// The issues, in the order of the rules.
    pub issues: Vec<Issue>,
}

impl Rule {
    /// An issue of this rule.
    #[must_use]
    pub fn issue(&self, address: &Url, evidence: impl Into<String>) -> Issue {
        Issue {
            rule: self.id.clone(),
            severity: self.severity,
            address: address.clone(),
            part: None,
            evidence: evidence.into(),
            related: Vec::new(),
        }
    }
}

impl Issue {
    /// The issue about one part of the page.
    #[must_use]
    pub fn about(mut self, part: impl Into<String>) -> Self {
        self.part = Some(part.into());
        self
    }

    /// The issue with the other pages it concerns.
    #[must_use]
    pub fn with_related(mut self, related: Vec<Url>) -> Self {
        self.related = related;
        self
    }

    /// The key that tells this issue apart from every other of the same crawl: rule, page and part.
    #[must_use]
    pub fn key(&self) -> String {
        let part = self.part.as_deref().unwrap_or_default();
        format!("{} {} {part}", self.rule, self.address)
    }
}
