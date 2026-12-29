// SPDX-License-Identifier: Apache-2.0
pub(crate) mod api;
mod handles;
pub(crate) mod jobs;
mod progress;
mod report;
pub(crate) mod store;
pub(crate) mod tables;

use ever_pinler_core::name::PartId;
use ever_pinler_social_source_api::Network;

const SOURCE: PartId = PartId::from_static("ever.social.treg");

fn network(name: &str) -> Option<Network> {
    Network::ALL
        .into_iter()
        .find(|platform| platform.as_str() == name)
}
