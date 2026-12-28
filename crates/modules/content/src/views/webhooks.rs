// SPDX-License-Identifier: Apache-2.0
//! Webhooks and their deliveries as the operations take and answer them.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::deliveries::Listed;
use crate::tables::kinds::{ArticleEvent, SendState};
use crate::tables::webhook;

/// A webhook somebody adds.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ContentWebhookInput)]
pub(crate) struct WebhookInput {
    /// The full address that takes the events, starting with https://.
    #[schema(min_length = 1, max_length = 2048, extensions(("x-trim" = json!(true))))]
    pub(crate) url: String,
}

/// Whether a webhook hears what happens.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ContentWebhookUpdate)]
pub(crate) struct WebhookUpdate {
    /// While it is off, events are not sent to it.
    pub(crate) enabled: bool,
}

/// An address that hears when an article is published or taken down.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContentWebhook)]
pub(crate) struct WebhookView {
    id: Uuid,
    url: String,
    enabled: bool,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    updated_at: OffsetDateTime,
}

impl From<webhook::Model> for WebhookView {
    fn from(row: webhook::Model) -> Self {
        Self {
            id: row.id,
            url: row.url,
            enabled: row.enabled,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// A new webhook with the secret it signs with. No other answer shows the secret.
#[derive(Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = NewContentWebhook)]
pub(crate) struct NewWebhookView {
    #[serde(flatten)]
    pub(crate) webhook: WebhookView,
    /// The site checks the signature of each request with it. It is shown this once.
    pub(crate) secret: String,
}

/// An event on its way to a webhook, or how it ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContentDelivery)]
pub(crate) struct DeliveryView {
    /// The site gets it with every try, in `pinler-delivery`.
    id: Uuid,
    webhook_id: Uuid,
    article_id: Uuid,
    event: ArticleEvent,
    /// The version of the article the event is about.
    #[schema(minimum = 1)]
    revision: i32,
    state: SendState,
    /// The tries that began since it was last sent by hand.
    #[schema(minimum = 0)]
    attempts: i32,
    /// When the next try is due, while it is queued.
    #[serde(with = "ever_pinler_core::moment")]
    available_at: OffsetDateTime,
    /// What the site answered to the last try. Null when it did not answer.
    #[schema(required = true)]
    response_status: Option<i32>,
    /// Why the last try did not arrive.
    #[schema(required = true)]
    error: Option<String>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    delivered_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    updated_at: OffsetDateTime,
    article_title: String,
}

impl From<Listed> for DeliveryView {
    fn from(listed: Listed) -> Self {
        let row = listed.delivery;
        Self {
            id: row.id,
            webhook_id: row.webhook_id,
            article_id: row.article_id,
            event: row.event,
            revision: row.revision,
            state: row.state,
            attempts: row.attempts,
            available_at: row.available_at,
            response_status: row.response_status,
            error: row.error,
            delivered_at: row.delivered_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
            article_title: listed.title,
        }
    }
}
