// SPDX-License-Identifier: Apache-2.0
//! A playbook: how one destination takes entries, as a file of the catalog says it.
//!
//! The member names are those of the files (`schema/destination.v1.json` of the catalog). The types read past a member
//! they do not know; the check of a file in `ever-pinler-destinations` refuses it, as the schema of the catalog does.

use ever_pinler_submissions_api::ProductKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What kind of place a destination is. A label for people: behaviour follows [`Method`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DestinationKind {
    /// A list on GitHub.
    CuratedList,
    /// A registry with a publishing route.
    Registry,
    /// A directory with a form.
    Directory,
    /// A launch site.
    LaunchPlatform,
}

impl DestinationKind {
    /// Every kind, in the order of the old list.
    pub const ALL: [Self; 4] = [
        Self::CuratedList,
        Self::Registry,
        Self::Directory,
        Self::LaunchPlatform,
    ];

    /// The word of the kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CuratedList => "curated-list",
            Self::Registry => "registry",
            Self::Directory => "directory",
            Self::LaunchPlatform => "launch-platform",
        }
    }

    /// The kind with this word.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == word)
    }
}

/// How a destination takes entries.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Method {
    /// A pull request on a GitHub repository.
    GithubPullRequest,
    /// An issue on a GitHub repository.
    GithubIssue,
    /// A registry with its own publishing route.
    RegistryApi,
    /// A form on a site, sent by a person.
    WebForm,
    /// The site's own API, server for agents or skill file, called with the customer's own key.
    AgentApi,
    /// The destination finds products by itself.
    None,
}

impl Method {
    /// Every method.
    pub const ALL: [Self; 6] = [
        Self::GithubPullRequest,
        Self::GithubIssue,
        Self::RegistryApi,
        Self::WebForm,
        Self::AgentApi,
        Self::None,
    ];

    /// The word of the method.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GithubPullRequest => "github-pull-request",
            Self::GithubIssue => "github-issue",
            Self::RegistryApi => "registry-api",
            Self::WebForm => "web-form",
            Self::AgentApi => "agent-api",
            Self::None => "none",
        }
    }
}

/// How much of sending Pinler may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Automation {
    /// Pinler may send after the person approved the exact content.
    Automatic,
    /// Pinler prepares the entry and the person sends it.
    Prepared,
    /// The destination takes nothing now.
    Closed,
}

impl Automation {
    /// The word.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Prepared => "prepared",
            Self::Closed => "closed",
        }
    }
}

/// How a Markdown list is cut into sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Sections {
    /// Under headings; the person picks one.
    ByHeading,
    /// One section, which the playbook names.
    Single,
}

/// Where a new line goes in a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Ordering {
    /// In the order of the letters.
    Alphabetical,
    /// At the end.
    Append,
}

/// The file an entry changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "layout", rename_all = "kebab-case")]
pub enum Target {
    /// One Markdown file with one line per product.
    #[serde(rename_all = "camelCase")]
    MarkdownList {
        /// `owner/name` on GitHub.
        repository: String,
        /// The file.
        file: String,
        /// How it is cut into sections.
        sections: Sections,
        /// The one section of a list with one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        section: Option<String>,
        /// Where a new line goes.
        ordering: Ordering,
    },
    /// One file per product.
    #[serde(rename_all = "camelCase")]
    FilePerEntry {
        /// `owner/name` on GitHub.
        repository: String,
        /// The template of its path.
        path: String,
        /// The template of its content.
        content: String,
    },
}

impl Target {
    /// The repository.
    #[must_use]
    pub fn repository(&self) -> &str {
        match self {
            Self::MarkdownList { repository, .. } | Self::FilePerEntry { repository, .. } => {
                repository
            }
        }
    }
}

/// The line of a Markdown list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EntryTemplate {
    /// The text of the item, without its bullet.
    pub template: String,
    /// The longest summary the list shows.
    pub summary_max_length: u32,
}

/// The text of a pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestTemplate {
    /// Its title.
    pub title: String,
    /// Its body; `Adds <name>: <summary>` when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// How many open pull requests one author may have. No file uses it yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_limit_per_author: Option<u32>,
}

/// The text of an issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct IssueTemplate {
    /// `owner/name` on GitHub.
    pub repository: String,
    /// Its title.
    pub title: String,
    /// Its body.
    pub body: String,
    /// The issue form of the repository, a path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
}

/// A length limit of a field of a form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FormField {
    /// Which field: `name`, `tagline`, `short`, `description`, `feature`, `story`, `priceText` or `message`.
    pub name: String,
    /// The fewest characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<u32>,
    /// The most characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
}

/// A web form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FormPage {
    /// The page of the form.
    pub url: String,
    /// The site of the form, when it lies on another site than the destination.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// A bot check guards the form, so a person sends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_check: Option<bool>,
    /// The length limits the site publishes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<FormField>>,
}

/// The destination's own search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Search {
    /// The address, with profile fields as `{{field|url}}`.
    pub url: String,
    /// The text a result shows for the product, when results link only to the destination's own pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#match: Option<String>,
}

/// The registry API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Registry {
    /// Always `mcp-registry`.
    pub api: String,
}

/// A way for an agent to send the entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRoute {
    /// `rest`, `mcp` or `skill`.
    pub kind: String,
    /// The page that describes it.
    pub docs: String,
    /// The endpoint, where it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// `none`, `token`, `oauth`, `device-code` or `api-key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<String>,
    /// The route makes a draft that the person confirms on the site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_only: Option<bool>,
}

/// Who runs this site and others on the same template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Operator {
    /// Its id, in kebab case.
    pub id: String,
    /// Its name.
    pub name: String,
}

/// A badge or a link back that the destination asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Backlink {
    /// `always`, `free-route`, `optional`, `asked` or `no`.
    pub required: String,
    /// `badge`, `link` or `either`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// `homepage`, `footer` or `any-page`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#where: Option<String>,
    /// After how many days the destination looks for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_after_days: Option<u32>,
}

impl Backlink {
    /// The destination asks for it, at least on its free route.
    #[must_use]
    pub fn is_asked_for(&self) -> bool {
        matches!(self.required.as_str(), "always" | "free-route")
    }
}

/// How a person signs in on the site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SignIn {
    /// The form opens only after a sign-in.
    pub required: bool,
    /// The accounts the site takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub providers: Option<Vec<String>>,
}

/// A route in, with its price.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// Its name.
    pub name: String,
    /// Its price.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    /// `USD`, `EUR` or `GBP`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// `once`, `month`, `quarter` or `year`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<String>,
    /// The price is the lowest of several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<bool>,
    /// What the link to the product is worth on this plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_kind: Option<String>,
}

/// How a launch site gives its day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Launch {
    /// `date` or `queue`.
    pub kind: String,
    /// `day` or `week`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cohort: Option<String>,
}

/// Something the maker has to do on the site first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EarnedStep {
    /// `vote` or `karma`.
    pub kind: String,
    /// How many.
    pub count: u32,
}

/// A value an eligibility rule compares with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Expected {
    /// Yes or no.
    Flag(bool),
    /// A word.
    Word(String),
}

/// A floor the destination publishes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EligibilityRule {
    /// What is compared, such as `repository.stars`.
    pub fact: String,
    /// The rule holds only for this route in: `free` or `paid`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// The smallest value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    /// The largest value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// The value must be there, or must not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub present: Option<bool>,
    /// The value must be this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<Expected>,
    /// What a person reads when it is not met.
    pub reason: String,
}

/// Another listing that is needed first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Requirement {
    /// The destination.
    pub destination: String,
    /// The state the entry there must have reached: `sent`, `accepted` or `listed`.
    pub state: String,
}

/// What the destination thinks of generated text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GeneratedText {
    /// Allowed.
    Allowed,
    /// Allowed when it is said.
    Disclose,
    /// Refused.
    Forbidden,
}

/// The rules of the destination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    /// What it thinks of generated text.
    pub generated_text: GeneratedText,
    /// The page of its rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules_url: Option<String>,
    /// What a person has to do, one sentence each.
    #[serde(default)]
    pub checklist: Vec<String>,
}

/// How many pull requests the list merged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Throughput {
    /// Merged in the last 90 days.
    pub merged_pull_requests90d: u32,
    /// Open now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_pull_requests: Option<u32>,
    /// The day it was counted.
    pub measured_at: String,
}

/// The review time the destination publishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    /// How many days.
    pub days: u32,
    /// `days` or `business-days`; left out, calendar days.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// The page that says it.
    pub source: String,
    /// The day it was read.
    pub read_at: String,
}

/// What a listing costs, in one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Cost {
    /// Free.
    #[default]
    Free,
    /// Free, with paid parts.
    Freemium,
    /// Paid.
    Paid,
    /// Not known.
    Unknown,
}

const fn sixty() -> u32 {
    60
}

/// How one destination takes entries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Playbook {
    /// Always 1.
    pub schema_version: u32,
    /// `github:owner/name`, `registry:<name>`, `directory:<name>` or `platform:<name>`.
    pub id: String,
    /// Rises with each change of the file.
    pub revision: u32,
    /// What kind of place it is.
    pub kind: DestinationKind,
    /// What people call it.
    pub name: String,
    /// Its page.
    pub url: String,
    /// What it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// What it is about.
    pub topics: Vec<String>,
    /// The kinds of product it takes.
    pub accepts: Vec<ProductKind>,
    /// Who runs it and other sites like it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator: Option<Operator>,
    /// How it takes entries.
    pub method: Method,
    /// How much of sending Pinler may do.
    pub automation: Automation,
    /// The file an entry changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    /// The line of a list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<EntryTemplate>,
    /// The text of a pull request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<PullRequestTemplate>,
    /// The text of an issue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<IssueTemplate>,
    /// The form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<FormPage>,
    /// Ways for an agent to send the entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents: Option<Vec<AgentRoute>>,
    /// How a person signs in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<SignIn>,
    /// What the maker has to do first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<EarnedStep>>,
    /// The routes in with their prices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plans: Option<Vec<Plan>>,
    /// What the link to the product is worth: `followed`, `not-followed`, `sponsored` or `followed-if`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_kind: Option<String>,
    /// A badge or a link back it asks for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backlink: Option<Backlink>,
    /// How a launch site gives its day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<Launch>,
    /// Its own search.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<Search>,
    /// Its registry API.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry: Option<Registry>,
    /// The floors it publishes.
    #[serde(default)]
    pub eligibility: Vec<EligibilityRule>,
    /// Other listings needed first.
    #[serde(default)]
    pub requires: Vec<Requirement>,
    /// Its rules.
    pub policy: Policy,
    /// How many pull requests it merged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub throughput: Option<Throughput>,
    /// What a listing costs.
    #[serde(default)]
    pub cost: Cost,
    /// The review time it publishes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
    /// The day somebody last read its rules, or nothing.
    pub verified_at: Option<String>,
    /// After how many days a reading counts as old.
    #[serde(default = "sixty")]
    pub stale_after_days: u32,
}

impl Playbook {
    /// It takes this kind of product.
    #[must_use]
    pub fn accepts(&self, kind: ProductKind) -> bool {
        self.accepts.contains(&kind)
    }

    /// The repository its entries go to: the target's, else the issue's.
    #[must_use]
    pub fn repository(&self) -> Option<&str> {
        let target = self.target.as_ref().map(Target::repository);
        target.or_else(|| self.issue.as_ref().map(|issue| issue.repository.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_short_file_gets_the_defaults() {
        let file = json!({
            "schemaVersion": 1,
            "id": "directory:example",
            "revision": 2,
            "kind": "directory",
            "name": "Example Directory",
            "url": "https://directory.example.com",
            "topics": ["databases"],
            "accepts": ["mcp-server"],
            "method": "web-form",
            "automation": "prepared",
            "form": { "url": "https://directory.example.com/submit" },
            "policy": { "generatedText": "allowed" },
            "verifiedAt": null
        });
        let playbook: Playbook = serde_json::from_value(file).expect("a playbook");
        assert_eq!(playbook.stale_after_days, 60);
        assert_eq!(playbook.cost, Cost::Free);
        assert!(playbook.eligibility.is_empty() && playbook.policy.checklist.is_empty());
        assert!(playbook.accepts(ProductKind::McpServer));
        assert!(!playbook.accepts(ProductKind::Library));
        assert_eq!(playbook.repository(), None);
    }
}
