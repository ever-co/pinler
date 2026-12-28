// SPDX-License-Identifier: Apache-2.0
//! The proof for one personal letter to somebody who did not join anything.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::address_rules::{is_given_out, is_read_there};
use crate::contact::Contact;
use crate::refusals::{no_source, source_forbids};
use crate::source::{AllowsMail, Basis, Source};

/// Where an address comes from, and that this place does not forbid a letter to it.
///
/// Only the module `people` issues one. Nobody else can write one down:
///
/// ```compile_fail
/// # use ever_pinler_people_api::{ContactId, OutreachProof};
/// # fn made(contact: ContactId, project: ever_pinler_projects_api::ProjectId) {
/// let proof = OutreachProof { contact, project };
/// # }
/// ```
///
/// It can be read back from JSON, so it guards against mistakes and is no lock. `delivery` asks for a new one right
/// before the send.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct OutreachProof {
    project: ProjectId,
    contact: ContactId,
    source: Source,
}

impl OutreachProof {
    /// The proof for this person as the project knows them, from the best source of their address.
    ///
    /// Without a source of an address the answer is [`no_source`], and [`source_forbids`] when each of them forbids mail.
    /// A source whose rules nobody read is taken, and the proof says so.
    pub fn issue(project: ProjectId, contact: &Contact) -> Result<Self, Problem> {
        let Some(address) = &contact.address else {
            return Err(no_source());
        };
        let brought = contact.sources.iter().filter(|one| one.brought_address);
        let brought: Vec<&Source> = brought.map(|one| &one.source).collect();
        if brought.is_empty() {
            return Err(no_source());
        }
        let is_open = |source: &&&Source| {
            source.allows_mail != AllowsMail::No && !is_read_there(source) && !is_given_out(address)
        };
        let best = brought.iter().filter(is_open).max_by_key(|source| {
            let is_named = source.basis != Basis::None;
            (is_named, source.allows_mail == AllowsMail::Yes, source.at)
        });
        let source = best.ok_or_else(source_forbids)?;
        Ok(Self {
            project,
            contact: contact.id,
            source: (*source).clone(),
        })
    }

    /// The project that may write.
    #[must_use]
    pub const fn project(&self) -> ProjectId {
        self.project
    }

    /// The person it may write to.
    #[must_use]
    pub const fn contact(&self) -> ContactId {
        self.contact
    }

    /// On what ground.
    #[must_use]
    pub const fn basis(&self) -> Basis {
        self.source.basis
    }

    /// Whether the place of the address lets people write to it. Never [`AllowsMail::No`].
    #[must_use]
    pub const fn allows_mail(&self) -> AllowsMail {
        self.source.allows_mail
    }

    /// When the address was read.
    #[must_use]
    pub const fn read_at(&self) -> OffsetDateTime {
        self.source.at
    }

    /// Where the address comes from.
    #[must_use]
    pub const fn source(&self) -> &Source {
        &self.source
    }
}
