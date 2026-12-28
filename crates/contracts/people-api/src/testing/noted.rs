// SPDX-License-Identifier: Apache-2.0
//! What the parts wrote down about people and companies, in memory.

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_projects_api::ProjectId;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{Fact, FactId, NewFact};

/// Whose facts: the id of a person or of a company.
pub(super) type Place = (WorkspaceId, ProjectId, Uuid);

/// The facts of everybody, in the order in which they were written.
#[derive(Debug, Clone, Default)]
pub(super) struct Noted(Vec<(Place, Fact)>);

impl Noted {
    /// Writes a fact down, unless something newer stands there, and answers the id of the one that stands there now.
    pub(super) fn put(&mut self, place: Place, fact: NewFact, new_id: FactId) -> FactId {
        let mut known = self.0.iter_mut().filter(|(at, _)| *at == place);
        let same =
            known.find(|(_, one)| (&one.fact.name, one.fact.about) == (&fact.name, fact.about));
        let Some((_, same)) = same else {
            self.0.push((place, Fact { id: new_id, fact }));
            return new_id;
        };
        if fact == same.fact || !fact.replaces(&same.fact) {
            return same.id;
        }
        *same = Fact { id: new_id, fact };
        new_id
    }

    /// Everything about somebody that still counts, by name.
    pub(super) fn of(&self, place: Place, now: OffsetDateTime) -> Vec<Fact> {
        let theirs = self.0.iter().filter(|(at, _)| *at == place);
        let counts = theirs.filter(|(_, one)| one.fact.counts_at(now));
        let mut facts: Vec<Fact> = counts.map(|(_, one)| one.clone()).collect();
        facts.sort_by(|one, other| {
            (&one.fact.name, one.fact.about).cmp(&(&other.fact.name, other.fact.about))
        });
        facts
    }

    pub(super) fn count(&self, place: Place) -> usize {
        self.0.iter().filter(|(at, _)| *at == place).count()
    }

    /// Gives the facts of one person to another one. Of two about the same thing the newer stays.
    pub(super) fn give(&mut self, from: Place, to: Place) {
        let (gone, stays): (Vec<_>, Vec<_>) = self.0.drain(..).partition(|(at, _)| *at == from);
        self.0 = stays;
        for (_, one) in gone {
            self.put(to, one.fact, one.id);
        }
    }

    pub(super) fn forget(&mut self, is_gone: impl Fn(&Place) -> bool) {
        self.0.retain(|(place, _)| !is_gone(place));
    }
}
