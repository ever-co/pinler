// SPDX-License-Identifier: Apache-2.0
//! The seam through which somebody proves that a site is theirs, `ownership.proof@1`.
//!
//! A proof is one way to show it: the owner puts something only they can put there, such as a record of the domain or a
//! tag on the home page. Each holds the token of one project ([`ProofToken`]) behind the same name, [`NAME`]. The module
//! of projects shows what every proof asks for ([`OwnershipProof::instructions`]), tries the proofs one after the other
//! ([`OwnershipProof::check`]), and shows the sentence of each when none of them holds.
//!
//! "Not proven" is an answer and no error: it says in one sentence, for the owner of the site, what is missing. So is
//! "nobody could look" ([`Proof::NotLooked`]), which says nothing about the marker: a site that is down for an hour is
//! still the site of its owner. Only a server that is set up wrongly answers an error.

#[cfg(feature = "testing")]
pub mod testing;

mod token;

use ever_pinler_core::contract;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use token::{NotAToken, ProofToken};

/// What the record and the tag are called.
pub const NAME: &str = "pinler-site-verification";

contract! {
    /// One way to show that a site is yours.
    pub trait OwnershipProof = "ownership.proof" @ 1, Contribution {
        /// What the owner of a site puts where, for a project with this token. It asks nobody.
        fn instructions(ProofToken) -> Marker as "instructions", resend Safe;
        /// Looks at the site now.
        fn check(Claim) -> Proof as "check", resend Safe;
    }
}

/// Somebody says that this site is theirs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Claim {
    /// The host name of the site.
    pub host: String,
    /// The token of their project.
    pub token: ProofToken,
}

/// What the owner of a site puts where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Marker {
    /// A text record of the host.
    Record {
        /// The value of the record.
        value: String,
    },
    /// A tag in the head of the home page.
    Tag {
        /// The tag as it is written into the page.
        html: String,
    },
}

/// What a look at a site found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Proof {
    /// The marker is there with the token of the project.
    Proven,
    /// It was looked for and is not there.
    Missing {
        /// What the owner has to do, in one sentence.
        why: String,
    },
    /// Nobody could look, for example because the site did not answer. It may be there or not.
    NotLooked {
        /// What stood in the way, in one sentence.
        why: String,
    },
}

impl Proof {
    /// It is not there, for this reason.
    #[must_use]
    pub fn missing(why: impl Into<String>) -> Self {
        Self::Missing { why: why.into() }
    }

    /// Nobody could look, for this reason.
    #[must_use]
    pub fn not_looked(why: impl Into<String>) -> Self {
        Self::NotLooked { why: why.into() }
    }
}
