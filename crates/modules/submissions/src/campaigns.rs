// SPDX-License-Identifier: Apache-2.0
//! The campaign of a product: targets proposed from the top of its goal's ranking, the person's decisions on them, and
//! the entries the pace lets come due.

use std::collections::{HashMap, HashSet};

use crate::operators::Operators;
use crate::ranking::Ranked;
use crate::tables::kinds::{Pace, State, TargetState};

/// The size of a campaign that names none.
pub(crate) const DEFAULT_SIZE: i32 = 25;
/// The sentence of a project without a campaign.
pub(crate) const NO_CAMPAIGN: &str = "This product has no submission plan yet. Save one first.";

/// What an approved target needs next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Next {
    /// An entry to prepare.
    Prepare,
    /// A draft for the person to approve.
    Approve,
    /// An approved entry to send.
    Send,
}

impl Next {
    pub(crate) const WORDS: [&'static str; 3] = ["prepare", "approve", "send"];

    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Prepare => "prepare",
            Self::Approve => "approve",
            Self::Send => "send",
        }
    }
}

/// What an approved target needs next, from the newest entry of its destination. A target stays due until its entry
/// goes out; one whose entry is on its way or closed is left to the entry itself.
pub(crate) const fn due_step(newest: Option<State>) -> Option<Next> {
    match newest {
        None => Some(Next::Prepare),
        Some(State::Draft) => Some(Next::Approve),
        Some(State::Approved) => Some(Next::Send),
        Some(_) => None,
    }
}

/// The days a pace counts back.
pub(crate) const fn pace_days(per: Pace) -> i64 {
    match per {
        Pace::Day => 1,
        Pace::Week => 7,
    }
}

/// What saving does to the targets: the decided ones move to their place in the new ranking, and proposals fill the
/// list up to its size.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// Decided targets the ranking still holds, with their new place.
    pub(crate) moved: Vec<(String, i32)>,
    /// New proposals with their place.
    pub(crate) proposed: Vec<(String, i32)>,
}

/// The plan of a save. Approved and dropped targets stay as the person left them and follow the new ranking's order;
/// approved ones count toward the size. `operators` holds the sites the product is on or goes to already, so no third
/// site of one operator is proposed; dropped sites do not count.
pub(crate) fn plan<'a>(
    ranked: &[Ranked<'a>],
    decided: &[(String, TargetState)],
    size: usize,
    mut operators: Operators<'a>,
) -> Plan {
    let place = |index: usize| i32::try_from(index + 1).unwrap_or(i32::MAX);
    let positions: HashMap<&str, i32> = ranked
        .iter()
        .enumerate()
        .map(|(index, item)| (item.playbook.id.as_str(), place(index)))
        .collect();
    let moved = decided.iter().filter_map(|(id, _)| {
        let position = positions.get(id.as_str())?;
        Some((id.clone(), *position))
    });
    let taken: HashSet<&str> = decided.iter().map(|(id, _)| id.as_str()).collect();
    let approved = decided
        .iter()
        .filter(|(_, state)| *state == TargetState::Approved)
        .count();
    let room = size.saturating_sub(approved);
    let open = ranked
        .iter()
        .enumerate()
        .filter(|(_, item)| item.is_open() && !taken.contains(item.playbook.id.as_str()))
        .filter(|(_, item)| operators.admit(item.playbook).is_ok());
    let proposed = open
        .take(room)
        .map(|(index, item)| (item.playbook.id.clone(), place(index)));
    Plan {
        moved: moved.collect(),
        proposed: proposed.collect(),
    }
}

/// How many entries may still come due: the pace less what went out in its window.
pub(crate) fn remaining(count: i32, sent: u64) -> u64 {
    let count = u64::try_from(count).unwrap_or_default();
    count.saturating_sub(sent)
}

#[cfg(test)]
mod tests {
    use super::{Next, due_step};
    use crate::tables::kinds::State;

    #[test]
    fn an_approved_target_is_due_until_its_entry_goes_out() {
        assert_eq!(due_step(None), Some(Next::Prepare));
        assert_eq!(due_step(Some(State::Draft)), Some(Next::Approve));
        assert_eq!(due_step(Some(State::Approved)), Some(Next::Send));
        for state in [
            State::Sending,
            State::Sent,
            State::Listed,
            State::Withdrawn,
            State::Declined,
        ] {
            assert_eq!(due_step(Some(state)), None, "{state:?}");
        }
    }
}
