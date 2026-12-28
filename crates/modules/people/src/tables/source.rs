// SPDX-License-Identifier: Apache-2.0
//! Where a person or a company comes from, one row for each place. A place that was wrong is struck and stays, because it
//! was once the reason why somebody was written to.

use ever_pinler_core::actor::Actor;
use sea_orm::FromJsonQueryResult;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::kinds::{AllowsMail, Basis, SourceKind, Subject};

/// Who did something, as a column keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct By(pub(crate) Actor);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_sources")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) subject: Subject,
    /// The id of the person or the company.
    pub(crate) subject_id: Uuid,
    pub(crate) kind: SourceKind,
    /// The site it was read at.
    pub(crate) host: Option<String>,
    /// Where exactly: the name of a file, a form, a page.
    pub(crate) place: String,
    /// The same as a web address.
    pub(crate) link: Option<String>,
    pub(crate) basis: Basis,
    pub(crate) allows_mail: AllowsMail,
    /// Whether it brought the address the person has now.
    pub(crate) gave_address: bool,
    /// The run of a tool that found it.
    pub(crate) run_id: Option<Uuid>,
    pub(crate) read_at: OffsetDateTime,
    pub(crate) noted_by: By,
    /// When the person was told that their address is here.
    pub(crate) told_at: Option<OffsetDateTime>,
    pub(crate) struck_at: Option<OffsetDateTime>,
    pub(crate) struck_why: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
