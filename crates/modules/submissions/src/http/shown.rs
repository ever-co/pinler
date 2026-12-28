// SPDX-License-Identifier: Apache-2.0
//! The record a change is about, as a person sees it when a tool that runs at once has to wait for them: its reading
//! tool, and the values that name it. The values of the call are shown with it.

use ever_pinler_core::name::ToolName;
use ever_pinler_plugin_api::decision::Decision;

/// An entry for a directory or a list.
pub(super) fn entry(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_submission"))
        .shows("Destination", "destination.name")
        .shows("State until now", "state")
}

/// A press release.
pub(super) fn release(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_press_release"))
        .shows("Press release", "headline")
        .shows("Kind", "kind")
        .shows("State until now", "state")
}

/// A page that carries a press release.
pub(super) fn pickup(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_press_distribution"))
        .shows("Page", "pickups[id=input.pickupId].url")
}

/// A page of the business on a directory.
pub(super) fn listing(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_local_listings"))
        .shows("Listing", "listings[id=input.listingId].url")
}

/// A site proposed for the directory.
pub(super) fn proposal(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_destination_proposals"))
        .shows("Site", "[id=input.proposalId].url")
}
