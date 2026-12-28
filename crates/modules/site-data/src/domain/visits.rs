// SPDX-License-Identifier: Apache-2.0
//! Visit figures: sessions, users, key events and revenue, where a measure no source gives stays unknown and is never
//! shown as 0, and revenue keeps each currency apart.

use std::collections::BTreeMap;

use super::figures::{Change, change, whole};

/// The visits of a group in a range. A measure no row gives is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct VisitSums {
    pub(crate) sessions: Option<i64>,
    pub(crate) users: Option<i64>,
    pub(crate) key_events: Option<i64>,
    /// Micros by currency.
    pub(crate) revenue: BTreeMap<String, i64>,
}

fn add(one: Option<i64>, other: Option<i64>) -> Option<i64> {
    match (one, other) {
        (Some(one), Some(other)) => Some(one.saturating_add(other)),
        (one, other) => one.or(other),
    }
}

impl VisitSums {
    /// Both together.
    #[must_use]
    pub(crate) fn plus(mut self, other: &Self) -> Self {
        self.sessions = add(self.sessions, other.sessions);
        self.users = add(self.users, other.users);
        self.key_events = add(self.key_events, other.key_events);
        for (currency, micros) in &other.revenue {
            let kept = self.revenue.entry(currency.clone()).or_default();
            *kept = kept.saturating_add(*micros);
        }
        self
    }

    /// The sessions, 0 when none were counted.
    #[must_use]
    pub(crate) fn sessions_counted(&self) -> i64 {
        self.sessions.unwrap_or_default()
    }
}

/// The measures some source of an answer gives. One that none gives stays `None` everywhere; one that some give counts
/// a missing value as 0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag for each measure of a visit, and each is set apart from the others"
)]
pub(crate) struct Given {
    pub(crate) sessions: bool,
    pub(crate) users: bool,
    pub(crate) key_events: bool,
    pub(crate) revenue: bool,
}

impl Given {
    /// What the sums show.
    #[must_use]
    pub(crate) fn of<'a>(sums: impl IntoIterator<Item = &'a VisitSums>) -> Self {
        sums.into_iter().fold(Self::default(), |given, sums| Self {
            sessions: given.sessions || sums.sessions.is_some(),
            users: given.users || sums.users.is_some(),
            key_events: given.key_events || sums.key_events.is_some(),
            revenue: given.revenue || !sums.revenue.is_empty(),
        })
    }

    /// The sums as an answer shows them: 0 for a measure given elsewhere, `None` for one given nowhere.
    #[must_use]
    pub(crate) fn shown(self, sums: &VisitSums) -> VisitSums {
        let shown = |given: bool, value: Option<i64>| given.then(|| value.unwrap_or_default());
        VisitSums {
            sessions: shown(self.sessions, sums.sessions),
            users: shown(self.users, sums.users),
            key_events: shown(self.key_events, sums.key_events),
            revenue: sums.revenue.clone(),
        }
    }

    /// The names of the measures given, as the answer names them.
    #[must_use]
    pub(crate) fn names(self) -> Vec<String> {
        let all = [
            ("sessions", self.sessions),
            ("users", self.users),
            ("keyEvents", self.key_events),
            ("revenue", self.revenue),
        ];
        let given = all.into_iter().filter(|(_, given)| *given);
        given.map(|(name, _)| name.to_owned()).collect()
    }
}

/// The change of a measure both ranges know.
#[must_use]
pub(crate) fn change_of(before: Option<i64>, after: Option<i64>) -> Option<Change> {
    let (before, after) = (before?, after?);
    Some(change(whole(before), whole(after)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sums(sessions: Option<i64>, revenue: &[(&str, i64)]) -> VisitSums {
        VisitSums {
            sessions,
            users: sessions,
            key_events: None,
            revenue: revenue
                .iter()
                .map(|(currency, micros)| ((*currency).to_owned(), *micros))
                .collect(),
        }
    }

    #[test]
    fn sums_add_up_by_measure_and_currency_and_keep_what_nobody_gives_unknown() {
        let one = sums(Some(10), &[("EUR", 5_000_000)]);
        let other = sums(None, &[("EUR", 1_000_000), ("USD", 2_000_000)]);
        let both = one.plus(&other);
        assert_eq!(both.sessions, Some(10));
        assert_eq!(both.key_events, None);
        let revenue: Vec<(&str, i64)> = both
            .revenue
            .iter()
            .map(|(name, micros)| (name.as_str(), *micros))
            .collect();
        assert_eq!(revenue, [("EUR", 6_000_000), ("USD", 2_000_000)]);
    }

    #[test]
    fn a_measure_given_somewhere_shows_zero_and_one_given_nowhere_stays_unknown() {
        let counted = sums(Some(4), &[]);
        let empty = sums(None, &[]);
        let given = Given::of([&counted, &empty]);
        assert_eq!(given.names(), ["sessions", "users"]);
        let shown = given.shown(&empty);
        assert_eq!((shown.sessions, shown.key_events), (Some(0), None));
        assert_eq!(shown.revenue, BTreeMap::new());
        let changed = change_of(Some(10), Some(15)).map(|change| change.difference);
        assert_eq!(changed, Some(5.0));
        assert!(change_of(None, Some(15)).is_none());
    }
}
