// SPDX-License-Identifier: Apache-2.0
//! The closed lists of values the tables keep, each as its text in the database.

use sea_orm::entity::prelude::*;

/// What a link of a project opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum LinkUse {
    /// The results report, read-only, until the link ends.
    #[sea_orm(string_value = "report")]
    Report,
    /// The listing badge and its evidence, until it is turned off.
    #[sea_orm(string_value = "badge")]
    Badge,
}

/// What the ranking orders by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Goal {
    /// The score.
    #[sea_orm(string_value = "fit")]
    Fit,
    /// Measured sites first, by referring domains.
    #[sea_orm(string_value = "authority")]
    Authority,
    /// Measured sites first, by visits a month.
    #[sea_orm(string_value = "reach")]
    Reach,
}

impl Goal {
    /// Every goal, as its word.
    pub(crate) const WORDS: [&'static str; 3] = ["fit", "authority", "reach"];

    /// The goal of a word, fit when none is given, none for a word of no goal.
    pub(crate) fn from_word(word: Option<&str>) -> Option<Self> {
        match word {
            None | Some("fit") => Some(Self::Fit),
            Some("authority") => Some(Self::Authority),
            Some("reach") => Some(Self::Reach),
            Some(_) => None,
        }
    }
}

/// The window of a campaign's pace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Pace {
    /// The last 24 hours.
    #[sea_orm(string_value = "day")]
    Day,
    /// The last 7 days.
    #[sea_orm(string_value = "week")]
    Week,
}

impl Pace {
    /// The pace of a word.
    pub(crate) fn parse(word: &str) -> Option<Self> {
        match word {
            "day" => Some(Self::Day),
            "week" => Some(Self::Week),
            _ => None,
        }
    }
}

/// What the weekly look found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum FoundKind {
    /// A site the answers of the research cite.
    #[sea_orm(string_value = "site")]
    Site,
    /// A GitHub list that prepared lists link to.
    #[sea_orm(string_value = "list")]
    List,
}

/// Where a campaign target stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum TargetState {
    /// Proposed from the ranking, waiting for the person.
    #[sea_orm(string_value = "proposed")]
    Proposed,
    /// The person wants an entry there.
    #[sea_orm(string_value = "approved")]
    Approved,
    /// The person left it out.
    #[sea_orm(string_value = "dropped")]
    Dropped,
}

/// Where an entry stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum State {
    /// Prepared, not approved yet.
    #[sea_orm(string_value = "draft")]
    Draft,
    /// The person approved this content.
    #[sea_orm(string_value = "approved")]
    Approved,
    /// Pinler sends it with the workspace account.
    #[sea_orm(string_value = "sending")]
    Sending,
    /// A send stopped and nobody knows whether it went out.
    #[sea_orm(string_value = "uncertain")]
    Uncertain,
    /// The destination asked the person something.
    #[sea_orm(string_value = "needs_you")]
    NeedsYou,
    /// It went out.
    #[sea_orm(string_value = "sent")]
    Sent,
    /// The destination took it.
    #[sea_orm(string_value = "accepted")]
    Accepted,
    /// The destination shows it.
    #[sea_orm(string_value = "listed")]
    Listed,
    /// The destination refused it.
    #[sea_orm(string_value = "declined")]
    Declined,
    /// It cannot go out.
    #[sea_orm(string_value = "failed")]
    Failed,
    /// The person left this destination out.
    #[sea_orm(string_value = "skipped")]
    Skipped,
    /// The person took it back before it went out.
    #[sea_orm(string_value = "withdrawn")]
    Withdrawn,
    /// The destination showed it and does no more.
    #[sea_orm(string_value = "removed")]
    Removed,
}

impl State {
    /// Every state, in the order the old app listed them.
    pub(crate) const ALL: [Self; 13] = [
        Self::Draft,
        Self::Approved,
        Self::Sending,
        Self::Uncertain,
        Self::NeedsYou,
        Self::Sent,
        Self::Accepted,
        Self::Listed,
        Self::Declined,
        Self::Failed,
        Self::Skipped,
        Self::Withdrawn,
        Self::Removed,
    ];

    /// The word of the state.
    pub(crate) fn word(self) -> String {
        self.to_value()
    }

    /// The state with this word.
    pub(crate) fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.to_value() == word)
    }
}

/// How an entry went out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Route {
    /// The person's own agent sent it.
    #[sea_orm(string_value = "agent")]
    Agent,
    /// The person sent it by hand.
    #[sea_orm(string_value = "manual")]
    Manual,
    /// Pinler sent it with the workspace account.
    #[sea_orm(string_value = "connection")]
    Connection,
}

/// Where a press release stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum ReleaseState {
    /// Being written, or changed since its approval.
    #[sea_orm(string_value = "draft")]
    Draft,
    /// The person approved this exact text.
    #[sea_orm(string_value = "approved")]
    Approved,
    /// Put away without being deleted.
    #[sea_orm(string_value = "archived")]
    Archived,
}

impl ReleaseState {
    /// Every state, as its word.
    pub(crate) const WORDS: [&'static str; 3] = ["draft", "approved", "archived"];

    /// The state of a word.
    pub(crate) fn parse(word: &str) -> Option<Self> {
        match word {
            "draft" => Some(Self::Draft),
            "approved" => Some(Self::Approved),
            "archived" => Some(Self::Archived),
            _ => None,
        }
    }
}

/// What the last read of a local listing found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum ListingCheck {
    /// Not read since it was added or since the business changed.
    #[sea_orm(string_value = "unchecked")]
    Unchecked,
    /// The page shows the same name, address and phone number.
    #[sea_orm(string_value = "matches")]
    Matches,
    /// The page leaves out or writes another name, address or phone number.
    #[sea_orm(string_value = "differs")]
    Differs,
    /// The page is gone.
    #[sea_orm(string_value = "gone")]
    Gone,
    /// The page could not be read: the site refused it, asked for a check that a person passes, or did not answer.
    #[sea_orm(string_value = "unreadable")]
    Unreadable,
}

/// What the last read of a page that carries a press release found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum PickupState {
    /// The page names the product or the headline.
    #[sea_orm(string_value = "live")]
    Live,
    /// The page answers without naming either.
    #[sea_orm(string_value = "missing")]
    Missing,
    /// The page is gone.
    #[sea_orm(string_value = "gone")]
    Gone,
    /// The page could not be read.
    #[sea_orm(string_value = "unreadable")]
    Unreadable,
}
