// SPDX-License-Identifier: Apache-2.0
//! What the operations take and answer.

mod articles;
mod event;
mod headlines;
mod published;
mod settings;
mod site;
mod suggestions;
mod tools;
mod webhooks;
mod writing;

use serde::{Deserialize, Deserializer};

pub(crate) use articles::{
    AboutTool, ApproveInput, ArticleChangeView, ArticleFilter, ArticleSummaryView, ArticleUpdate,
    ArticleView, BriefArticleView, BriefProjectView, BriefView, DraftInput, RestoreInput,
    RulesView, VersionSummaryView, VersionView,
};
pub(crate) use event::EventView;
pub(crate) use headlines::{
    AddedInput, AddedSummary, AddedView, HeadlineFilter, HeadlineUpdate, HeadlineView, QueueView,
    SkippedView,
};
pub(crate) use published::{ArticleKind, PublishedFilter, PublishedSummaryView, PublishedView};
pub(crate) use settings::{DOMAIN_NAMES, SettingsInput, SettingsView};
pub(crate) use site::{SiteInput, SiteView};
pub(crate) use suggestions::{SuggestInput, SuggestedSummary, SuggestedView};
pub(crate) use tools::{RevisionQuery, ToolInput, ToolPriceQuery, ToolWritingView, WriteToolInput};
pub(crate) use webhooks::{DeliveryView, NewWebhookView, WebhookInput, WebhookUpdate, WebhookView};
pub(crate) use writing::{AttemptView, PriceQuery, PriceView, WriteInput, WriterView};

/// A member that may be left out, given, or given as null.
#[expect(
    clippy::option_option,
    reason = "a member left out stays as it is, and null clears it"
)]
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    read: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(read).map(Some)
}
