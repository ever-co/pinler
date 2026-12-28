// SPDX-License-Identifier: Apache-2.0
//! Made-up sites, for tests of what asks for a proof.
//!
//! [`FakeSites`] stands in for the domains and the pages of a test, and [`FakeSites::proof`] is one way to look at them.
//! It opens no connection.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};

use crate::{Claim, Marker, NAME, OwnershipProof, Proof, ProofToken};

/// Where a made-up proof looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    /// The records of the domain.
    Record,
    /// The home page.
    Tag,
}

#[derive(Debug, Default)]
struct Sites {
    marks: BTreeSet<(Place, String, String)>,
    silent: BTreeSet<Place>,
    broken: BTreeMap<Place, CallError>,
    asked: Vec<(Place, String)>,
}

/// Sites in memory. A copy shares the same ones.
#[derive(Debug, Clone, Default)]
pub struct FakeSites(Arc<Mutex<Sites>>);

impl FakeSites {
    /// The owner of a site puts the token there.
    pub fn mark(&self, place: Place, host: &str, token: &str) {
        let mark = (place, host.to_owned(), token.to_owned());
        self.sites().marks.insert(mark);
    }

    /// The owner takes everything away again.
    pub fn clear(&self) {
        self.sites().marks.clear();
    }

    /// From now on nothing answers at this place, until [`Self::speak`].
    pub fn fall_silent(&self, place: Place) {
        self.sites().silent.insert(place);
    }

    /// Every place answers again.
    pub fn speak(&self) {
        self.sites().silent.clear();
    }

    /// The next look at this place does not come to an answer.
    pub fn break_next(&self, place: Place, error: CallError) {
        self.sites().broken.insert(place, error);
    }

    /// Every look at a site, in order.
    #[must_use]
    pub fn asked(&self) -> Vec<(Place, String)> {
        self.sites().asked.clone()
    }

    /// The proof that looks at this place.
    #[must_use]
    pub fn proof(&self, place: Place) -> FakeProof {
        let sites = self.clone();
        FakeProof { place, sites }
    }

    fn sites(&self) -> MutexGuard<'_, Sites> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One way to look at [`FakeSites`].
#[derive(Debug, Clone)]
pub struct FakeProof {
    place: Place,
    sites: FakeSites,
}

#[async_trait]
impl OwnershipProof for FakeProof {
    async fn instructions(&self, _: &Call, token: ProofToken) -> Answer<Marker> {
        Ok(match self.place {
            Place::Record => Marker::Record {
                value: format!("{NAME}={token}"),
            },
            Place::Tag => Marker::Tag {
                html: format!("<meta name=\"{NAME}\" content=\"{token}\">"),
            },
        })
    }

    async fn check(&self, _: &Call, Claim { host, token }: Claim) -> Answer<Proof> {
        let mut sites = self.sites.sites();
        sites.asked.push((self.place, host.clone()));
        if let Some(error) = sites.broken.remove(&self.place) {
            return Err(error);
        }
        let what = match self.place {
            Place::Record => "record",
            Place::Tag => "tag",
        };
        if sites.silent.contains(&self.place) {
            let why = format!("{host} did not answer for a made-up {what}.");
            return Ok(Proof::not_looked(why));
        }
        let mark = (self.place, host, String::from(token));
        if sites.marks.contains(&mark) {
            return Ok(Proof::Proven);
        }
        let (_, host, _) = mark;
        Ok(Proof::missing(format!("{host} has no made-up {what}.")))
    }
}
