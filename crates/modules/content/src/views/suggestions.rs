// SPDX-License-Identifier: Apache-2.0
//! Suggestions as the operation takes and answers them.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::HeadlineView;

/// How many headlines somebody wants suggested.
#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = SuggestContentHeadlinesInput)]
pub(crate) struct SuggestInput {
    /// Most headlines to add in this request.
    #[schema(nullable = false, minimum = 1, maximum = 50, default = 10)]
    pub(crate) limit: Option<usize>,
}

/// How much research there was and what became of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ContentSuggestionsSummary)]
pub(crate) struct SuggestedSummary {
    pub(crate) inserted: usize,
    /// Researched queries not planned yet.
    pub(crate) available: usize,
    /// Queries the settings or the open headlines ruled out in this request.
    pub(crate) refused: usize,
    /// Completed keyword research runs read.
    pub(crate) runs: usize,
}

/// The headlines a request suggested.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = ContentSuggestions)]
pub(crate) struct SuggestedView {
    pub(crate) inserted: Vec<HeadlineView>,
    pub(crate) summary: SuggestedSummary,
}
