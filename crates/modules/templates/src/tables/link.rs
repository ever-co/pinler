// SPDX-License-Identifier: Apache-2.0
//! An address that a text of a project leads to, and what answered there last. It belongs to the project, because several
//! texts lead to the same page.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

/// What came of the last try.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
pub(crate) enum LinkState {
    /// The page is there.
    Works,
    /// The server says that it is not there, or that it cannot show it.
    Gone,
    /// The server answered, and nobody can tell from it what a person would see.
    Unclear,
    /// It could not be opened, for the reason beside it.
    NotReached,
    /// It leads on to an address that nobody opens, because that could use it up.
    NotOpened,
}

/// Why a page was not reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
pub(crate) enum WhyNot {
    NoAnswer,
    Refused,
    NoSuchName,
    CertificateExpired,
    /// It is for another name, or signed by nobody known.
    CertificateUnfit,
    /// The name leads into a private network.
    NotPublic,
    /// A port or a form of address that is none of the web.
    NotOfTheWeb,
    /// It led on and on.
    InCircles,
    Other,
}

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "templates_links")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    /// The SHA-256 of the address, because an address can be longer than a key may be.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) address_key: String,
    pub(crate) address: String,
    /// The last time somebody asked for a try, and the try that took it up.
    pub(crate) asked_at: OffsetDateTime,
    pub(crate) try_id: Uuid,
    /// When there is room for this try, because a limit was reached.
    pub(crate) later_at: Option<OffsetDateTime>,
    /// Nothing before the first answer.
    pub(crate) state: Option<LinkState>,
    pub(crate) status: Option<i32>,
    pub(crate) why_not: Option<WhyNot>,
    /// The site that could not be opened, when redirects led there.
    pub(crate) led_to: Option<String>,
    pub(crate) tried_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
