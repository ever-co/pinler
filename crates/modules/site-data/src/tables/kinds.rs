// SPDX-License-Identifier: Apache-2.0
//! The closed lists of values the tables keep, each as its text in the database.

use sea_orm::entity::prelude::*;

/// Where a connection stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum ConnectionState {
    /// Its first import runs.
    #[sea_orm(string_value = "first_import")]
    FirstImport,
    /// Read every day.
    #[sea_orm(string_value = "ready")]
    Ready,
    /// The service refused the account; nothing is read until a person connects it again.
    #[sea_orm(string_value = "refused")]
    Refused,
    /// Switched off by a person; its data stays.
    #[sea_orm(string_value = "off")]
    Off,
}

/// Which data a day or an import is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Data {
    /// Search rows and totals.
    #[sea_orm(string_value = "search")]
    Search,
    /// Visits.
    #[sea_orm(string_value = "visits")]
    Visits,
}

/// What became of reading a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum DayState {
    /// Not read yet.
    #[sea_orm(string_value = "waiting")]
    Waiting,
    /// Read whole.
    #[sea_orm(string_value = "read")]
    Read,
    /// Read up to the row limit of the source, with whole totals of search, or without the visits it held back.
    #[sea_orm(string_value = "cut")]
    Cut,
    /// The source gave nothing for it.
    #[sea_orm(string_value = "empty")]
    Empty,
    /// Reading it failed; the reason says why.
    #[sea_orm(string_value = "failed")]
    Failed,
}

/// The channel of a visit, in Pinler's own list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Channel {
    /// From the free results of a search engine.
    #[sea_orm(string_value = "organic_search")]
    OrganicSearch,
    /// From an answer engine.
    #[sea_orm(string_value = "answer_engine")]
    AnswerEngine,
    /// From a paid search result.
    #[sea_orm(string_value = "paid_search")]
    PaidSearch,
    /// From a link on another site.
    #[sea_orm(string_value = "referral")]
    Referral,
    /// From a social network.
    #[sea_orm(string_value = "social")]
    Social,
    /// From a mail.
    #[sea_orm(string_value = "email")]
    Email,
    /// Typed or from a bookmark.
    #[sea_orm(string_value = "direct")]
    Direct,
    /// None of these.
    #[sea_orm(string_value = "other")]
    Other,
}

/// What the index knows of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum IndexState {
    /// Not asked yet.
    #[sea_orm(string_value = "waiting")]
    Waiting,
    /// In the index.
    #[sea_orm(string_value = "indexed")]
    Indexed,
    /// Not in the index.
    #[sea_orm(string_value = "not_indexed")]
    NotIndexed,
    /// The source would not say; the reason says why.
    #[sea_orm(string_value = "failed")]
    Failed,
}

/// Who asked for a check of the index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum AskedBy {
    /// A person, on a screen.
    #[sea_orm(string_value = "person")]
    Person,
    /// An agent, through its tools.
    #[sea_orm(string_value = "agent")]
    Agent,
    /// The schedule of this module.
    #[sea_orm(string_value = "schedule")]
    Schedule,
    /// Another module, through the service.
    #[sea_orm(string_value = "module")]
    Module,
}

/// What a day of quota counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum QuotaKind {
    /// Pages looked up in the index.
    #[sea_orm(string_value = "inspect")]
    Inspect,
}

/// Why an import runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum ImportKind {
    /// The first one of a connection, newest day first.
    #[sea_orm(string_value = "first")]
    First,
    /// The days of the last days again, and the new one.
    #[sea_orm(string_value = "daily")]
    Daily,
    /// Days asked for by a person, or found missing.
    #[sea_orm(string_value = "repair")]
    Repair,
}

/// Where an import stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum ImportState {
    /// Planned.
    #[sea_orm(string_value = "waiting")]
    Waiting,
    /// Reading days.
    #[sea_orm(string_value = "running")]
    Running,
    /// Every day read, or given up on with its reason.
    #[sea_orm(string_value = "done")]
    Done,
    /// Stopped; the reason says why.
    #[sea_orm(string_value = "failed")]
    Failed,
}
