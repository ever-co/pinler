// SPDX-License-Identifier: Apache-2.0
//! For tests: the fake of this contract, a few made-up people, and the suite that fake and module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

mod companies;
pub mod conformance;
mod fake;
mod noted;
mod row;

use ever_pinler_core::actor::Actor;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::TEST_NOW;
use serde::Deserialize;

pub use companies::FakeCompanies;
pub use fake::FakePeople;

use crate::{AllowsMail, Basis, FillRule, FindOrCreate, Profile, Source, SourceKind, Whom};

const PEOPLE: &str = include_str!("../../fixtures/people.json");

/// A made-up person of the file, as a project would write them down.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MadeUpPerson {
    /// Who.
    pub whom: Whom,
    /// What is known about them.
    pub profile: Profile,
    /// Where they come from.
    pub source: Source,
    /// Their tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Whether they only show a first project how people look.
    #[serde(default)]
    pub example: bool,
}

/// Six people, in this order: one who signed up, a customer, one with a login and no address, an address of a page that
/// allows mail, one of a page that forbids it, and an example.
#[must_use]
pub fn made_up_people() -> Vec<MadeUpPerson> {
    serde_json::from_str(PEOPLE).expect("the file of made-up people")
}

/// A source that says nothing against mail: somebody typed the person in.
#[must_use]
pub fn typed() -> Source {
    Source {
        kind: SourceKind::Typed,
        place: "a call".to_owned(),
        host: None,
        at: TEST_NOW,
        basis: Basis::Customer,
        allows_mail: AllowsMail::Unknown,
    }
}

/// Somebody with this address, wanted in a project by whoever runs the installation. Nothing else is known.
#[must_use]
pub fn with_address(project: ProjectId, address: &str) -> FindOrCreate {
    FindOrCreate {
        project,
        whom: Whom::Address(address.into()),
        profile: Profile::default(),
        source: typed(),
        fill: FillRule::EmptyOnly,
        actor: Actor::LocalOwner,
    }
}
