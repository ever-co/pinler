// SPDX-License-Identifier: Apache-2.0
//! What the module refuses, with the sentence a person reads.

use ever_pinler_core::problem::Problem;

/// No such campaign in this project.
#[must_use]
pub fn campaign_not_found() -> Problem {
    Problem::not_found("Campaign was not found.")
}

/// The record stands in another campaign that is not over. `until` is its last day, in words, where it has one.
#[must_use]
pub fn in_another_campaign(name: &str, until: Option<&str>) -> Problem {
    let until = until.map_or_default(|day| format!(" until {day}"));
    let sentence = format!("This is part of {name}{until}. One campaign at a time can use it.");
    Problem::conflict("in_another_campaign", sentence).with("campaign", name)
}

/// A yes holds the row, or it went out already.
#[must_use]
pub fn row_is_held() -> Problem {
    let sentence = "This is in a plan somebody approved. Change it in the campaign.";
    Problem::conflict("row_is_held", sentence)
}

/// The budget has no room for this.
#[must_use]
pub fn nothing_left() -> Problem {
    let sentence = "The budget of this campaign is used up. An owner can raise it.";
    Problem::conflict("budget_used_up", sentence)
}
