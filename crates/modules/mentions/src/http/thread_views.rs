// SPDX-License-Identifier: Apache-2.0
//! What the operations of threads answer beside the thread itself.

use serde::Serialize;
use utoipa::ToSchema;

use crate::domain::threads::kinds::ThreadState;
use crate::domain::threads::timing::FollowUpSettings;
use crate::domain::threads::view::ThreadView;
use crate::threads::lists::Counts;

/// How many threads are in each state.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = OutreachThreadCounts)]
pub(crate) struct ThreadCountsView {
    sent: u64,
    replied: u64,
    needs_you: u64,
    agreed: u64,
    live: u64,
    removed: u64,
    declined: u64,
    no_answer: u64,
    redirected: u64,
}

impl From<&Counts> for ThreadCountsView {
    fn from(counts: &Counts) -> Self {
        Self {
            sent: counts.of(ThreadState::Sent),
            replied: counts.of(ThreadState::Replied),
            needs_you: counts.of(ThreadState::NeedsYou),
            agreed: counts.of(ThreadState::Agreed),
            live: counts.of(ThreadState::Live),
            removed: counts.of(ThreadState::Removed),
            declined: counts.of(ThreadState::Declined),
            no_answer: counts.of(ThreadState::NoAnswer),
            redirected: counts.of(ThreadState::Redirected),
        }
    }
}

/// One page of the threads of a project.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OutreachThreadList)]
pub(crate) struct ThreadsView {
    pub(crate) threads: Vec<ThreadView>,
    pub(crate) total: u64,
    pub(crate) counts: ThreadCountsView,
    pub(crate) follow_ups_due: u64,
    pub(crate) follow_up_settings: FollowUpSettings,
    pub(crate) limit: u64,
    pub(crate) offset: u64,
}
