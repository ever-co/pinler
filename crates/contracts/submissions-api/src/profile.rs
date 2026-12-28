// SPDX-License-Identifier: Apache-2.0
//! The product profile, as the old API answered it.

use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// What kind of product it is. Destinations say which kinds they take.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum ProductKind {
    /// A server of the model context protocol.
    McpServer,
    /// An agent.
    AiAgent,
    /// A library.
    Library,
    /// A command line tool.
    Cli,
    /// A tool for developers.
    DeveloperTool,
    /// An application in the browser.
    WebApp,
    /// A hosted service.
    Saas,
    /// An API.
    Api,
    /// A dataset.
    Dataset,
    /// A plugin of another program.
    Plugin,
    /// An application for phones.
    MobileApp,
    /// An application for computers.
    DesktopApp,
    /// A template.
    Template,
    /// Anything else.
    Other,
}

impl ProductKind {
    /// Every kind, in the order of the old list.
    pub const ALL: [Self; 14] = [
        Self::McpServer,
        Self::AiAgent,
        Self::Library,
        Self::Cli,
        Self::DeveloperTool,
        Self::WebApp,
        Self::Saas,
        Self::Api,
        Self::Dataset,
        Self::Plugin,
        Self::MobileApp,
        Self::DesktopApp,
        Self::Template,
        Self::Other,
    ];

    /// The word of the kind, as files and answers write it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::McpServer => "mcp-server",
            Self::AiAgent => "ai-agent",
            Self::Library => "library",
            Self::Cli => "cli",
            Self::DeveloperTool => "developer-tool",
            Self::WebApp => "web-app",
            Self::Saas => "saas",
            Self::Api => "api",
            Self::Dataset => "dataset",
            Self::Plugin => "plugin",
            Self::MobileApp => "mobile-app",
            Self::DesktopApp => "desktop-app",
            Self::Template => "template",
            Self::Other => "other",
        }
    }

    /// The kind with this word.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == word)
    }
}

/// How the product is paid for.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Pricing {
    /// Free.
    Free,
    /// Free, with paid parts.
    Freemium,
    /// Paid.
    Paid,
    /// Open source.
    OpenSource,
}

impl Pricing {
    /// Every way, in the order of the old list.
    pub const ALL: [Self; 4] = [Self::Free, Self::Freemium, Self::Paid, Self::OpenSource];

    /// The word, as answers write it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Freemium => "freemium",
            Self::Paid => "paid",
            Self::OpenSource => "open-source",
        }
    }

    /// The way with this word.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|way| way.as_str() == word)
    }
}

/// What GitHub says about the repository of the product. A value GitHub did not give is `null`. Times stay as GitHub
/// wrote them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryFacts {
    /// When the repository was made.
    pub created_at: Option<String>,
    /// Its stars.
    pub stars: Option<u64>,
    /// Its forks.
    pub forks: Option<u64>,
    /// Its licence, as an SPDX id where GitHub knows one, else its name.
    pub license: Option<String>,
    /// It is archived.
    pub archived: Option<bool>,
    /// How many releases it has.
    pub release_count: Option<u64>,
    /// When the first release was published.
    pub first_release_at: Option<String>,
    /// When somebody last pushed to it.
    pub pushed_at: Option<String>,
}

/// The product of a project, as a person described it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProductProfile {
    /// The project.
    pub project_id: ProjectId,
    /// Rises by one when one of the ten values a destination shows changes.
    pub revision: u32,
    /// What people call the product, 1 to 160 characters.
    pub name: String,
    /// Its kind.
    pub kind: ProductKind,
    /// One line, 1 to 500 characters.
    pub summary: String,
    /// What it does, 1 to 2000 characters.
    pub description: String,
    /// Its website, `https`.
    pub website_url: Option<String>,
    /// Its repository, `https://github.com/owner/name` without a last slash.
    pub repository_url: Option<String>,
    /// Its licence, 1 to 80 characters.
    pub license: Option<String>,
    /// How it is paid for.
    pub pricing: Pricing,
    /// It is open source.
    pub open_source: bool,
    /// Up to 12 categories of 1 to 60 characters.
    pub categories: Vec<String>,
    /// What GitHub said about the repository, or nothing when nobody read it since the repository changed.
    pub facts: Option<RepositoryFacts>,
    /// When GitHub was read.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub facts_read_at: Option<OffsetDateTime>,
    /// When it was first saved.
    #[serde(with = "ever_pinler_core::moment")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub created_at: OffsetDateTime,
    /// When one of the ten values last changed.
    #[serde(with = "ever_pinler_core::moment")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub updated_at: OffsetDateTime,
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::datetime;

    use super::*;

    fn project() -> ProjectId {
        let id = serde_json::from_value(json!("0b7f1c3e-2a4d-4e5f-8a9b-0c1d2e3f4a5b"));
        id.expect("an id")
    }

    /// The answer of `PUT /v1/projects/<id>/profile` in the recording `tests/golden/api/submissions.jsonl`, after the
    /// facts were read.
    #[test]
    fn a_profile_is_written_as_the_old_api_wrote_it() {
        let made = datetime!(2026-03-02 09:00:20 UTC);
        let facts = RepositoryFacts {
            created_at: Some("2026-01-10T00:00:00Z".to_owned()),
            stars: Some(42),
            forks: Some(3),
            license: Some("MIT".to_owned()),
            archived: Some(false),
            release_count: Some(2),
            first_release_at: Some("2026-02-01T00:00:00Z".to_owned()),
            pushed_at: Some("2026-12-01T00:00:00Z".to_owned()),
        };
        let profile = ProductProfile {
            project_id: project(),
            revision: 1,
            name: "Pg Bridge".to_owned(),
            kind: ProductKind::McpServer,
            summary: "Query PostgreSQL databases from any MCP client.".to_owned(),
            description: "A server that exposes read-only PostgreSQL queries.".to_owned(),
            website_url: None,
            repository_url: Some("https://github.com/example-org/pg-bridge".to_owned()),
            license: Some("MIT".to_owned()),
            pricing: Pricing::OpenSource,
            open_source: true,
            categories: vec!["databases".to_owned()],
            facts: Some(facts),
            facts_read_at: Some(made),
            created_at: made,
            updated_at: made,
        };
        let written = serde_json::to_value(&profile).expect("JSON");
        let expected = json!({
            "projectId": "0b7f1c3e-2a4d-4e5f-8a9b-0c1d2e3f4a5b", "revision": 1, "name": "Pg Bridge",
            "kind": "mcp-server", "summary": "Query PostgreSQL databases from any MCP client.",
            "description": "A server that exposes read-only PostgreSQL queries.", "websiteUrl": null,
            "repositoryUrl": "https://github.com/example-org/pg-bridge", "license": "MIT", "pricing": "open-source",
            "openSource": true, "categories": ["databases"],
            "facts": {
                "forks": 3, "stars": 42, "license": "MIT", "archived": false, "pushedAt": "2026-12-01T00:00:00Z",
                "createdAt": "2026-01-10T00:00:00Z", "releaseCount": 2, "firstReleaseAt": "2026-02-01T00:00:00Z"
            },
            "factsReadAt": "2026-03-02T09:00:20.000Z", "createdAt": "2026-03-02T09:00:20.000Z",
            "updatedAt": "2026-03-02T09:00:20.000Z"
        });
        assert_eq!(written, expected);
        let read: ProductProfile = serde_json::from_value(written).expect("read back");
        assert_eq!(read, profile);
    }

    #[test]
    fn the_words_of_kinds_and_prices_are_the_old_ones() {
        let kinds: Vec<&str> = ProductKind::ALL.iter().map(|kind| kind.as_str()).collect();
        let old = "mcp-server, ai-agent, library, cli, developer-tool, web-app, saas, api, dataset, plugin, mobile-app, desktop-app, template, other";
        assert_eq!(kinds.join(", "), old);
        for kind in ProductKind::ALL {
            let written = serde_json::to_value(kind).expect("JSON");
            assert_eq!(written, json!(kind.as_str()));
            assert_eq!(ProductKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(ProductKind::parse("robot"), None);
        let prices: Vec<&str> = Pricing::ALL.iter().map(|way| way.as_str()).collect();
        assert_eq!(prices, ["free", "freemium", "paid", "open-source"]);
        for way in Pricing::ALL {
            assert_eq!(
                serde_json::to_value(way).expect("JSON"),
                json!(way.as_str())
            );
            assert_eq!(Pricing::parse(way.as_str()), Some(way));
        }
    }
}
