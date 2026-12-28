// SPDX-License-Identifier: Apache-2.0
//! The hours of a week in which the people of a sender react.

use ever_pinler_inbox_api::SenderId;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How many clicks and answers are needed before an hour is offered.
pub const REACTIONS_NEEDED: u32 = 50;

/// How many days clicks and answers count.
pub const DAYS_OF_REACTIONS: i64 = 90;

/// Asks when the people of a sender react. A sender of another project is not found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskGoodHours {
    /// The project.
    pub project: ProjectId,
    /// The sender.
    pub sender: SenderId,
}

/// Two hours in a row on one day of the week, in the time zone of the sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct GoodHour {
    /// The day, from 1 for Monday to 7 for Sunday.
    pub weekday: u8,
    /// The hour at which they begin, from 0 to 22.
    pub from: u8,
    /// The hour at which they end, from 2 to 24.
    pub until: u8,
    /// How many clicks and answers came in them.
    pub reactions: u32,
}

/// When the people of a sender react, from its clicks and answers of the last [`DAYS_OF_REACTIONS`]. It is about all of
/// them together, and nothing is said about one person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GoodHours {
    /// How many clicks and answers there were.
    pub reactions: u32,
    /// How many are needed before an hour is offered, [`REACTIONS_NEEDED`].
    pub needed: u32,
    /// The two hours with the most of them, the earlier ones of the week when others have as many. Nothing while there are
    /// too few.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best: Option<GoodHour>,
}

impl GoodHours {
    /// Finds the best hours among the clicks and answers of a sender, each a weekday from 1 to 7, an hour from 0 to 23 and
    /// how many came in it.
    #[must_use]
    pub fn among(counted: impl IntoIterator<Item = (u8, u8, u32)>) -> Self {
        let mut week = [[0_u32; 24]; 7];
        let mut reactions = 0_u32;
        for (weekday, hour, count) in counted {
            let day = usize::from(weekday).checked_sub(1);
            let place = day.and_then(|day| week.get_mut(day)?.get_mut(usize::from(hour)));
            if let Some(place) = place {
                *place = place.saturating_add(count);
                reactions = reactions.saturating_add(count);
            }
        }
        let is_enough = reactions >= REACTIONS_NEEDED;
        Self {
            reactions,
            needed: REACTIONS_NEEDED,
            best: is_enough.then(|| busiest(&week)).flatten(),
        }
    }
}

fn busiest(week: &[[u32; 24]; 7]) -> Option<GoodHour> {
    let days = (1_u8..).zip(week);
    let hours = days.flat_map(|(weekday, day)| {
        let pairs = (0_u8..).zip(day.windows(2));
        pairs.map(move |(from, pair)| GoodHour {
            weekday,
            from,
            until: from + 2,
            reactions: pair.iter().fold(0, |sum, one| sum.saturating_add(*one)),
        })
    });
    hours.reduce(|best, one| {
        if one.reactions > best.reactions {
            one
        } else {
            best
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TUESDAY: u8 = 2;
    const SUNDAY: u8 = 7;

    #[test]
    fn an_hour_is_offered_from_50_clicks_and_answers_on() {
        let few = GoodHours::among([(TUESDAY, 9, 30), (TUESDAY, 10, 19)]);
        assert_eq!((few.reactions, few.needed, few.best), (49, 50, None));
        let enough = GoodHours::among([(TUESDAY, 9, 30), (TUESDAY, 10, 20)]);
        let tuesday = GoodHour {
            weekday: TUESDAY,
            from: 9,
            until: 11,
            reactions: 50,
        };
        assert_eq!(enough.best, Some(tuesday));
        assert_eq!(GoodHours::among([]).best, None);
    }

    #[test]
    fn two_hours_that_are_equal_to_others_are_the_earlier_ones() {
        let equal = GoodHours::among([(SUNDAY, 23, 40), (TUESDAY, 0, 40)]);
        let best = equal.best.expect("an hour");
        assert_eq!((best.weekday, best.from, best.until), (TUESDAY, 0, 2));
        let late = GoodHours::among([(SUNDAY, 23, 40), (TUESDAY, 0, 39)]);
        let best = late.best.expect("an hour");
        assert_eq!((best.weekday, best.from, best.until), (SUNDAY, 22, 24));
    }

    #[test]
    fn an_hour_that_is_none_counts_nowhere() {
        let odd = GoodHours::among([(0, 9, 60), (8, 9, 60), (TUESDAY, 24, 60)]);
        assert_eq!((odd.reactions, odd.best), (0, None));
    }
}
