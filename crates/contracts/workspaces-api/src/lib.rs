// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `workspaces`, and never read from its tables: who may do what in a workspace, and
//! whom an integration key belongs to.
//!
//! With the feature `testing` there is a fake in memory and the suite that the fake and the module both pass.

mod keys;
mod memberships;
#[cfg(feature = "testing")]
pub mod testing;

pub use keys::{IntegrationKey, IntegrationKeys, KeyDigest, KeyScope};
pub use memberships::{Member, Membership, Memberships, OwnerName, PersonWorkspace};
