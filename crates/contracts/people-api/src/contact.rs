// SPDX-License-Identifier: Apache-2.0
//! A person as one project knows them.

use ever_pinler_core::id::ContactId;
use ever_pinler_mail_api::Address;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::profile::Profile;
use crate::source::KnownSource;
use crate::whom::Elsewhere;

/// How many ids a person has in a project beside their own.
pub const MAX_ALSO: usize = 20;

/// A person with everything this project learned about them, and nothing another one did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Contact {
    /// Their id, the same in every project of the workspace.
    pub id: ContactId,
    /// The other ids they have in this project, at most [`MAX_ALSO`]: of people merged into them here, and of an address
    /// they have or had. Whoever keeps rows about a person keeps them on the id they were made with, and answers for all
    /// of these.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<ContactId>,
    /// Their address, or nothing for somebody known by a login only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<Address>,
    /// The logins they have elsewhere.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elsewhere: Vec<Elsewhere>,
    /// Their details.
    pub profile: Profile,
    /// The tags this project gave them, in the order of the alphabet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Where they come from, the oldest first.
    pub sources: Vec<KnownSource>,
    /// Whether they are made up, to show a first project how people look. Nothing is sent to them and nobody counts them.
    #[serde(default)]
    pub example: bool,
    /// Since when this project knows them.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub known_since: OffsetDateTime,
    /// When this project last changed something about them.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub changed_at: OffsetDateTime,
}

/// The answer of `find-or-create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FoundPerson {
    /// The person as this project knows them now.
    pub contact: Contact,
    /// Whether this project did not know them before. It says nothing about other projects.
    pub new_here: bool,
}

/// One answer of `read`. The two ids differ when the person was merged into another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadContact {
    /// The id that was asked for.
    pub asked: ContactId,
    /// The person it belongs to now.
    pub contact: Contact,
}

/// What `delivery` needs to know of a person right before a send, and nothing more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ToSend {
    /// The id that was asked for.
    pub asked: ContactId,
    /// The person it belongs to now.
    pub contact: ContactId,
    /// The other ids they have in this project. "Do not write" at one of them holds for all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<ContactId>,
    /// Their address, or nothing when none is known.
    pub address: Option<Address>,
    /// Their name.
    pub name: Option<String>,
    /// The language they read.
    pub locale: Option<String>,
    /// The country they live in.
    pub country: Option<String>,
    /// The time zone they live in, for a time where they are.
    pub time_zone: Option<String>,
    /// Where they work.
    pub company: Option<String>,
    /// The sites the address was read at. Empty as soon as the person gave it themselves.
    pub hosts: Vec<String>,
    /// Whether they are made up. Nothing is sent to them.
    pub example: bool,
}

impl Contact {
    /// Whether this id is one of theirs in this project.
    #[must_use]
    pub fn is(&self, id: ContactId) -> bool {
        self.id == id || self.also.contains(&id)
    }

    /// The sites their address was read at, each once. Empty as soon as they gave it themselves, because then it does
    /// not matter who else read it.
    #[must_use]
    pub fn address_hosts(&self) -> Vec<String> {
        let brought = self.sources.iter().filter(|one| one.brought_address);
        let sources: Vec<_> = brought.map(|one| &one.source).collect();
        if sources
            .iter()
            .any(|source| source.kind.is_from_the_person())
        {
            return Vec::new();
        }
        let mut hosts: Vec<String> = sources.iter().flat_map(|source| source.hosts()).collect();
        hosts.sort_unstable();
        hosts.dedup();
        hosts
    }

    /// What is needed to send them something. `asked` is the id a caller had.
    #[must_use]
    pub fn to_send(&self, asked: ContactId) -> ToSend {
        ToSend {
            asked,
            contact: self.id,
            also: self.also.clone(),
            address: self.address.clone(),
            name: self.profile.name(),
            locale: self.profile.locale.clone(),
            country: self.profile.country.clone(),
            time_zone: self.profile.time_zone.clone(),
            company: self.profile.company.clone(),
            hosts: self.address_hosts(),
            example: self.example,
        }
    }
}
