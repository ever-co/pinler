// SPDX-License-Identifier: Apache-2.0
//! What the operations of the destinations and the profile take and answer.

use ever_pinler_destination_api::{DestinationKind, Playbook, Review, Throughput};
use ever_pinler_destinations::{effective_automation, is_stale};
use ever_pinler_submissions_api::{Pricing, ProductKind, ProductProfile, RepositoryFacts};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::schema::{
    AdditionalProperties, Array, ArrayBuilder, Object, ObjectBuilder, Type,
};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::terms::TermsView;

/// An object whose members the catalog or a step decides.
pub(crate) fn free_object() -> Object {
    let object = ObjectBuilder::new().schema_type(Type::Object);
    let any = AdditionalProperties::FreeForm(true);
    object.additional_properties(Some(any)).build()
}

/// The schema of a word of a closed list.
pub(crate) fn words(values: &[&str]) -> Object {
    let word = ObjectBuilder::new().schema_type(Type::String);
    word.enum_values(Some(values.iter().copied())).build()
}

fn destination_kinds() -> Object {
    let all = DestinationKind::ALL.map(DestinationKind::as_str);
    words(&all)
}

/// A kind asked for in a search: a word of the list, or the old sentence.
fn kind_asked() -> Object {
    let all = DestinationKind::ALL.map(DestinationKind::as_str);
    let word = ObjectBuilder::new().schema_type(Type::String);
    let word = word.enum_values(Some(all));
    word.extensions(Some(said(crate::refusals::UNKNOWN_KIND)))
        .build()
}

/// A text searched for: up to 120 characters, or the old sentence.
fn search_text() -> Object {
    let text = ObjectBuilder::new()
        .schema_type(Type::String)
        .max_length(Some(120));
    text.extensions(Some(said(crate::refusals::LONG_SEARCH)))
        .build()
}

/// The sentence a refusal of this value says.
fn said(sentence: &str) -> Extensions {
    Extensions::from_iter([("x-message", json!(sentence))])
}

fn product_kinds() -> Object {
    let all = ProductKind::ALL.map(ProductKind::as_str);
    words(&all)
}

/// The kinds of product a destination takes.
fn product_kind_list() -> Array {
    ArrayBuilder::new().items(product_kinds()).build()
}

fn pricings() -> Object {
    let all = Pricing::ALL.map(Pricing::as_str);
    words(&all)
}

fn methods() -> Object {
    words(&[
        "github-pull-request",
        "github-issue",
        "registry-api",
        "web-form",
        "agent-api",
        "none",
    ])
}

fn automations() -> Object {
    words(&["automatic", "prepared", "closed"])
}

pub(crate) fn generated_texts() -> Object {
    words(&["allowed", "disclose", "forbidden"])
}

fn costs() -> Object {
    words(&["free", "freemium", "paid", "unknown"])
}

/// Up to 12 categories of 1 to 60 characters.
fn categories() -> Array {
    let category = ObjectBuilder::new().schema_type(Type::String);
    let category = category.min_length(Some(1)).max_length(Some(60));
    ArrayBuilder::new()
        .items(category)
        .max_items(Some(12))
        .build()
}

/// The word of a value of the catalog, as its file writes it.
pub(crate) fn word<T: Serialize>(value: &T) -> String {
    let written = serde_json::to_value(value).unwrap_or_default();
    written.as_str().unwrap_or_default().to_owned()
}

/// The pull requests a list merged, as the catalog measured them.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ThroughputView {
    #[serde(rename = "mergedPullRequests90d")]
    pub(crate) merged_pull_requests_90d: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = u32)]
    pub(crate) open_pull_requests: Option<u32>,
    #[schema(format = Date)]
    pub(crate) measured_at: String,
}

impl From<&Throughput> for ThroughputView {
    fn from(measured: &Throughput) -> Self {
        Self {
            merged_pull_requests_90d: measured.merged_pull_requests90d,
            open_pull_requests: measured.open_pull_requests,
            measured_at: measured.measured_at.clone(),
        }
    }
}

/// The review time the destination publishes, with the page that says it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReviewView {
    #[schema(minimum = 0)]
    pub(crate) days: u32,
    /// `days` or `business-days` when the page says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) unit: Option<String>,
    #[schema(format = Uri)]
    pub(crate) source: String,
    #[schema(format = Date)]
    pub(crate) read_at: String,
}

impl From<&Review> for ReviewView {
    fn from(review: &Review) -> Self {
        Self {
            days: review.days,
            unit: review.unit.clone(),
            source: review.source.clone(),
            read_at: review.read_at.clone(),
        }
    }
}

/// A destination as a list shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DestinationSummary)]
pub(crate) struct DestinationSummaryView {
    pub(crate) id: String,
    pub(crate) name: String,
    #[schema(schema_with = destination_kinds)]
    pub(crate) kind: String,
    #[schema(format = Uri)]
    pub(crate) url: String,
    pub(crate) description: Option<String>,
    pub(crate) topics: Vec<String>,
    #[schema(schema_with = product_kind_list)]
    pub(crate) accepts: Vec<ProductKind>,
    #[schema(schema_with = methods)]
    pub(crate) method: String,
    /// Automatic only while the rules were checked recently. Otherwise Pinler prepares and the person sends.
    #[schema(schema_with = automations)]
    pub(crate) automation: String,
    #[schema(schema_with = costs)]
    pub(crate) cost: String,
    #[schema(format = Date)]
    pub(crate) verified_at: Option<String>,
    pub(crate) stale: bool,
    pub(crate) throughput: Option<ThroughputView>,
    /// Whether the destination takes text a model wrote, takes it with a note saying so, or refuses it.
    #[schema(schema_with = generated_texts)]
    pub(crate) generated_text: String,
    /// The review time the destination publishes, with the page that says it. Null when it publishes none.
    pub(crate) review: Option<ReviewView>,
}

impl DestinationSummaryView {
    pub(crate) fn of(playbook: &Playbook, now: OffsetDateTime) -> Self {
        Self {
            id: playbook.id.clone(),
            name: playbook.name.clone(),
            kind: playbook.kind.as_str().to_owned(),
            url: playbook.url.clone(),
            description: playbook.description.clone(),
            topics: playbook.topics.clone(),
            accepts: playbook.accepts.clone(),
            method: playbook.method.as_str().to_owned(),
            automation: effective_automation(playbook, now).as_str().to_owned(),
            cost: word(&playbook.cost),
            verified_at: playbook.verified_at.clone(),
            stale: is_stale(playbook, now),
            throughput: playbook.throughput.as_ref().map(ThroughputView::from),
            generated_text: word(&playbook.policy.generated_text),
            review: playbook.review.as_ref().map(ReviewView::from),
        }
    }
}

/// A destination with its whole playbook.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Destination)]
pub(crate) struct DestinationView {
    #[serde(flatten)]
    pub(crate) summary: DestinationSummaryView,
    /// What the destination asks of whoever enters, and what it gives back.
    pub(crate) terms: TermsView,
    /// The catalog entry as published, including target file, entry template, eligibility and policy.
    #[schema(schema_with = free_object)]
    pub(crate) playbook: Value,
}

impl DestinationView {
    pub(crate) fn of(playbook: &Playbook, now: OffsetDateTime) -> Self {
        Self {
            summary: DestinationSummaryView::of(playbook, now),
            terms: TermsView::of(playbook),
            playbook: serde_json::to_value(playbook).unwrap_or_else(|_| json!({})),
        }
    }
}

/// The search of the catalog.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct DestinationSearch {
    /// Text matched against the name, id, description and topics.
    #[param(schema_with = search_text)]
    pub(crate) q: Option<String>,
    /// Only destinations of this kind.
    #[param(schema_with = kind_asked)]
    pub(crate) kind: Option<String>,
}

/// One destination.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct DestinationLookup {
    /// Destination identifier, such as github:owner/repo or registry:name.
    pub(crate) id: String,
}

/// What GitHub says about the repository of the product.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = RepositoryFacts)]
pub(crate) struct RepositoryFactsView {
    #[schema(format = DateTime)]
    pub(crate) created_at: Option<String>,
    pub(crate) stars: Option<u64>,
    pub(crate) forks: Option<u64>,
    pub(crate) license: Option<String>,
    #[schema(value_type = bool)]
    pub(crate) archived: Option<bool>,
    pub(crate) release_count: Option<u64>,
    #[schema(format = DateTime)]
    pub(crate) first_release_at: Option<String>,
    #[schema(format = DateTime)]
    pub(crate) pushed_at: Option<String>,
}

impl From<RepositoryFacts> for RepositoryFactsView {
    fn from(facts: RepositoryFacts) -> Self {
        Self {
            created_at: facts.created_at,
            stars: facts.stars,
            forks: facts.forks,
            license: facts.license,
            archived: facts.archived,
            release_count: facts.release_count,
            first_release_at: facts.first_release_at,
            pushed_at: facts.pushed_at,
        }
    }
}

/// The product of a project, as a person described it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ProductProfile)]
pub(crate) struct ProfileView {
    pub(crate) project_id: Uuid,
    #[schema(minimum = 1)]
    pub(crate) revision: u32,
    #[schema(min_length = 1, max_length = 160)]
    pub(crate) name: String,
    #[schema(schema_with = product_kinds)]
    pub(crate) kind: String,
    /// One sentence, the way a list entry describes the product.
    #[schema(min_length = 1, max_length = 500)]
    pub(crate) summary: String,
    #[schema(min_length = 1, max_length = 2000)]
    pub(crate) description: String,
    /// Public https address.
    #[schema(format = Uri)]
    pub(crate) website_url: Option<String>,
    #[schema(
        pattern = r"^https://github\.com/[A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9._-]{1,100}/?$"
    )]
    pub(crate) repository_url: Option<String>,
    #[schema(max_length = 80)]
    pub(crate) license: Option<String>,
    #[schema(schema_with = pricings)]
    pub(crate) pricing: String,
    pub(crate) open_source: bool,
    #[schema(schema_with = categories)]
    pub(crate) categories: Vec<String>,
    #[schema(required = true)]
    pub(crate) facts: Option<RepositoryFactsView>,
    #[schema(format = DateTime)]
    pub(crate) facts_read_at: Option<String>,
    #[schema(format = DateTime)]
    pub(crate) created_at: String,
    #[schema(format = DateTime)]
    pub(crate) updated_at: String,
}

impl From<ProductProfile> for ProfileView {
    fn from(profile: ProductProfile) -> Self {
        let written = serde_json::to_value(&profile).unwrap_or_default();
        let moment = |name: &str| written[name].as_str().map(str::to_owned);
        Self {
            project_id: profile.project_id.uuid(),
            revision: profile.revision,
            name: profile.name,
            kind: profile.kind.as_str().to_owned(),
            summary: profile.summary,
            description: profile.description,
            website_url: profile.website_url,
            repository_url: profile.repository_url,
            license: profile.license,
            pricing: profile.pricing.as_str().to_owned(),
            open_source: profile.open_source,
            categories: profile.categories,
            facts: profile.facts.map(RepositoryFactsView::from),
            facts_read_at: moment("factsReadAt"),
            created_at: moment("createdAt").unwrap_or_default(),
            updated_at: moment("updatedAt").unwrap_or_default(),
        }
    }
}

/// What a person saves of the product.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ProductProfileInput)]
pub(crate) struct ProfileInput {
    #[schema(min_length = 1, max_length = 160, extensions(("x-trim" = json!(true))))]
    pub(crate) name: String,
    #[schema(schema_with = product_kinds)]
    pub(crate) kind: String,
    /// One sentence, the way a list entry describes the product.
    #[schema(min_length = 1, max_length = 500, extensions(("x-trim" = json!(true))))]
    pub(crate) summary: String,
    #[schema(min_length = 1, max_length = 2000, extensions(("x-trim" = json!(true))))]
    pub(crate) description: String,
    /// Public https address.
    #[serde(default)]
    #[schema(format = Uri)]
    pub(crate) website_url: Option<String>,
    #[serde(default)]
    #[schema(
        pattern = r"^https://github\.com/[A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9._-]{1,100}/?$",
        extensions(("x-message" = json!(crate::refusals::REPOSITORY)))
    )]
    pub(crate) repository_url: Option<String>,
    #[serde(default)]
    #[schema(min_length = 1, max_length = 80, extensions(("x-trim" = json!(true))))]
    pub(crate) license: Option<String>,
    #[schema(schema_with = pricings)]
    pub(crate) pricing: String,
    pub(crate) open_source: bool,
    #[serde(default)]
    #[schema(schema_with = categories)]
    pub(crate) categories: Option<Vec<String>>,
}

/// The product's public description, the only part of the profile a link shows.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ProductLine {
    name: String,
    kind: String,
    summary: String,
}

impl ProductLine {
    pub(crate) fn of(profile: &ProductProfile) -> Self {
        Self {
            name: profile.name.clone(),
            kind: profile.kind.as_str().to_owned(),
            summary: profile.summary.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_keep_their_words() {
        let kinds = destination_kinds();
        let written = serde_json::to_value(kinds).expect("JSON");
        let expected = json!(["curated-list", "registry", "directory", "launch-platform"]);
        assert_eq!(written["enum"], expected);
        let written = serde_json::to_value(categories()).expect("JSON");
        assert_eq!(written["items"]["maxLength"], 60);
        assert_eq!(
            word(&ever_pinler_destination_api::Cost::Freemium),
            "freemium"
        );
    }
}
