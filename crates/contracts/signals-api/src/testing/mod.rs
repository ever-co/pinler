// SPDX-License-Identifier: Apache-2.0
//! For tests: the fake of this contract, and the suite that fake and module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    clippy::panic,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;

use ever_pinler_core::actor::Actor;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::CountedIds;

pub use fake::FakeWatches;

use crate::{NewWatch, StartWatch, Watched};

/// The start of a free watch over a page of the made-up project with this number, under a key of its own.
#[must_use]
pub fn start_of(address: &str, project: u64) -> StartWatch {
    let watch = NewWatch {
        project: ProjectId(CountedIds::nth(project)),
        title: None,
        what: Watched::Page {
            address: address.to_owned(),
            part: None,
        },
        kinds: Vec::new(),
        every: None,
        what_for: None,
    };
    StartWatch {
        key: format!("test:{address}"),
        watch,
        read_a_month_micros: 0,
        actor: Actor::LocalOwner,
    }
}
