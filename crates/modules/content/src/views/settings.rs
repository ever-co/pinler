// SPDX-License-Identifier: Apache-2.0
//! The settings of the articles as the operations take and answer them.

use ever_pinler_projects_api::ProjectId;
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::schema::{Array, ArrayBuilder, Object, ObjectBuilder, SchemaType, Type};
use uuid::Uuid;

use super::present;
use crate::settings::{Choices, Settings};
use crate::tables::kinds::Period;

pub(crate) const DOMAIN_NAMES: &str = "Enter each site as a domain name, such as example.org.";
const REFRESH_DAYS: &str = "Read the pages again every 7 or 30 days, or 0 for never.";

/// Up to 50 texts, each without the spaces around it.
fn texts_of(longest: usize) -> Array {
    let trimmed = Extensions::from_iter([("x-trim", json!(true))]);
    let text = ObjectBuilder::new()
        .schema_type(Type::String)
        .min_length(Some(1))
        .max_length(Some(longest))
        .extensions(Some(trimmed));
    ArrayBuilder::new().items(text).max_items(Some(50)).build()
}

fn topics() -> Array {
    texts_of(120)
}

fn topics_to_avoid() -> Array {
    let mut topics = topics();
    topics.description = Some("Topics no headline may mention.".to_owned());
    topics
}

fn competitors() -> Array {
    let mut names = texts_of(253);
    names.description = Some("Names and domains no headline may mention.".to_owned());
    names
}

/// The names are checked after their spaces are gone, so the refusal has one sentence.
fn domains() -> Array {
    let name = ObjectBuilder::new().schema_type(Type::String).format(Some(
        utoipa::openapi::SchemaFormat::Custom("hostname".to_owned()),
    ));
    let mut names = ArrayBuilder::new().items(name).max_items(Some(50)).build();
    names.description = Some(
        "Domains whose links stay followed when nofollowExternalLinks is on, subdomains included."
            .to_owned(),
    );
    names
}

fn days(description: &str) -> Object {
    ObjectBuilder::new()
        .schema_type(SchemaType::new(Type::Integer))
        .enum_values(Some([0, 7, 30]))
        .description(Some(description))
        .build()
}

fn days_asked() -> Object {
    let mut days = days(
        "Read the sitemaps and Search Console for pages to link to every 7 or 30 days, starting now. 0 reads them only on request.",
    );
    days.extensions = Some(Extensions::from_iter([("x-message", json!(REFRESH_DAYS))]));
    days
}

fn days_kept() -> Object {
    days(
        "How often Pinler reads the sitemaps and Search Console again for pages to link to. 0 reads them only on request.",
    )
}

/// What a person changes about the articles. A member left out keeps its value.
#[expect(
    clippy::option_option,
    reason = "a member left out stays as it is, and null clears it"
)]
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = ContentSettingsInput)]
pub(crate) struct SettingsInput {
    #[schema(nullable = false, max_length = 2000, extensions(("x-trim" = json!(true))))]
    pub(crate) audience: Option<String>,
    #[schema(schema_with = topics)]
    pub(crate) cover: Option<Vec<String>>,
    #[schema(schema_with = topics_to_avoid)]
    pub(crate) avoid: Option<Vec<String>>,
    #[schema(schema_with = competitors)]
    pub(crate) excluded_competitors: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, pattern = "^[a-z]{2,3}(-[A-Z]{2})?$")]
    pub(crate) language: Option<Option<String>>,
    #[schema(nullable = false, minimum = 0, maximum = 100)]
    pub(crate) pace_count: Option<i32>,
    #[schema(nullable = false)]
    pub(crate) pace_period: Option<Period>,
    #[schema(nullable = false)]
    pub(crate) autopilot: Option<bool>,
    /// Mark links to other sites nofollow in the article HTML. Links to the project domain stay followed.
    #[schema(nullable = false)]
    pub(crate) nofollow_external_links: Option<bool>,
    #[schema(schema_with = domains)]
    pub(crate) followed_domains: Option<Vec<String>>,
    #[schema(schema_with = days_asked)]
    pub(crate) link_refresh_days: Option<i32>,
}

impl SettingsInput {
    pub(crate) fn write_into(&self, choices: &mut Choices) {
        keep(&mut choices.audience, self.audience.as_ref());
        keep(&mut choices.cover, self.cover.as_ref());
        keep(&mut choices.avoid, self.avoid.as_ref());
        let competitors = self.excluded_competitors.as_ref();
        keep(&mut choices.excluded_competitors, competitors);
        keep(&mut choices.language, self.language.as_ref());
        keep(&mut choices.pace_count, self.pace_count.as_ref());
        keep(&mut choices.pace_period, self.pace_period.as_ref());
        keep(&mut choices.autopilot, self.autopilot.as_ref());
        let nofollow = self.nofollow_external_links.as_ref();
        keep(&mut choices.nofollow_external_links, nofollow);
        let followed = self.followed_domains.as_ref();
        keep(&mut choices.followed_domains, followed);
        let days = self.link_refresh_days.as_ref();
        keep(&mut choices.link_refresh_days, days);
    }
}

/// Changes a value to the one that was sent.
fn keep<T: Clone>(value: &mut T, sent: Option<&T>) {
    if let Some(sent) = sent {
        value.clone_from(sent);
    }
}

/// What the articles of a project are about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContentSettings)]
pub(crate) struct SettingsView {
    pub(crate) project_id: Uuid,
    /// 0 until the settings are first saved.
    #[schema(minimum = 0)]
    pub(crate) revision: i32,
    /// Who the articles are written for.
    pub(crate) audience: String,
    /// Topics the articles cover.
    pub(crate) cover: Vec<String>,
    /// Topics no headline may mention.
    pub(crate) avoid: Vec<String>,
    /// Names and domains no headline may mention.
    pub(crate) excluded_competitors: Vec<String>,
    /// Article language. Null follows the project language.
    #[schema(required = true)]
    pub(crate) language: Option<String>,
    /// Articles written per period. 0 writes nothing on its own.
    #[schema(minimum = 0, maximum = 100)]
    pub(crate) pace_count: i32,
    pub(crate) pace_period: Period,
    /// When true, suggested headlines go straight to the queue.
    pub(crate) autopilot: bool,
    /// When true, links to other sites carry rel="nofollow" in the HTML Pinler builds, except links to the project domain
    /// and to followedDomains.
    pub(crate) nofollow_external_links: bool,
    /// Sites whose links stay followed, subdomains included.
    pub(crate) followed_domains: Vec<String>,
    #[schema(schema_with = days_kept)]
    pub(crate) link_refresh_days: i32,
    /// When the next scheduled read is due. Null while the reads are not scheduled.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    pub(crate) link_refresh_due_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    pub(crate) created_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    pub(crate) updated_at: Option<OffsetDateTime>,
}

impl SettingsView {
    pub(crate) fn of(project: ProjectId, settings: Settings) -> Self {
        let choices = settings.choices;
        Self {
            project_id: project.uuid(),
            revision: settings.revision,
            audience: choices.audience,
            cover: choices.cover,
            avoid: choices.avoid,
            excluded_competitors: choices.excluded_competitors,
            language: choices.language,
            pace_count: choices.pace_count,
            pace_period: choices.pace_period,
            autopilot: choices.autopilot,
            nofollow_external_links: choices.nofollow_external_links,
            followed_domains: choices.followed_domains,
            link_refresh_days: choices.link_refresh_days,
            link_refresh_due_at: settings.link_refresh_due_at,
            created_at: settings.saved.map(|(created, _)| created),
            updated_at: settings.saved.map(|(_, updated)| updated),
        }
    }
}
