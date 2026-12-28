// SPDX-License-Identifier: Apache-2.0
//! Somebody as one project knows them. Another project of the same workspace has a row of its own, and nothing here says
//! so.

use std::collections::BTreeMap;

use sea_orm::FromJsonQueryResult;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

use super::kinds::{AddressState, Basis, SourceKind};

/// The fields a project has of its own, by their key, as far as somebody has a value in them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct OwnFields(pub(crate) BTreeMap<String, String>);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_persons")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    /// The id the workspace has for their address or their login.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) contact_id: Uuid,
    /// In the one form in which addresses are kept, so there is no second column to compare with.
    pub(crate) address: Option<String>,
    /// What is behind the @.
    pub(crate) address_site: Option<String>,
    /// The address this id was made for. It stays when they get another one, and leads to them.
    pub(crate) first_address: Option<String>,
    /// Where they have a login.
    pub(crate) host: Option<String>,
    /// The name they have there.
    pub(crate) login: Option<String>,
    /// The page about them there.
    pub(crate) link: Option<String>,
    /// First and last name as one.
    pub(crate) name: Option<String>,
    pub(crate) first_name: Option<String>,
    pub(crate) last_name: Option<String>,
    /// The name as it is compared and sorted.
    pub(crate) name_form: Option<String>,
    /// Where they work, in the words of the project. The row of the company is found by its site.
    pub(crate) company: Option<String>,
    pub(crate) company_id: Option<Uuid>,
    /// Since when they work there, when somebody said so.
    pub(crate) company_since: Option<Date>,
    pub(crate) phone: Option<String>,
    pub(crate) country: Option<String>,
    pub(crate) language: Option<String>,
    pub(crate) time_zone: Option<String>,
    /// What came along with them from a form or a file. What people write down later are notes of their own.
    pub(crate) note: Option<String>,
    pub(crate) own_fields: OwnFields,
    /// The best ground any of their sources gives for writing to them.
    pub(crate) basis: Basis,
    /// How they got in first.
    pub(crate) source_kind: SourceKind,
    /// Of all their ids, so a merge can give somebody more than the 50 one id keeps.
    pub(crate) source_count: i32,
    pub(crate) address_state: AddressState,
    pub(crate) address_checked_at: Option<OffsetDateTime>,
    /// They belong to somebody who tries things out.
    pub(crate) test: bool,
    /// They work with the owner of the project.
    pub(crate) internal: bool,
    /// They are made up.
    pub(crate) example: bool,
    /// Everything a search looks through, as it is compared.
    pub(crate) search_form: String,
    pub(crate) last_heard_at: Option<OffsetDateTime>,
    pub(crate) last_written_at: Option<OffsetDateTime>,
    /// Until when somebody who did not give the address themselves has to be told that it is here.
    pub(crate) told_by: Option<Date>,
    /// The person this id leads to in this project: one they were merged into, or whose new address this is. That row
    /// leads nowhere, so nobody has to follow two steps.
    pub(crate) merged_into: Option<Uuid>,
    /// Whom this id was given to first. After one more merge that is somebody else than the person it leads to, and when
    /// that merge is taken back it says with whom this id goes.
    pub(crate) joined_to: Option<Uuid>,
    pub(crate) removed_at: Option<OffsetDateTime>,
    /// Since when something is changed that a followed segment may ask about. The oldest is looked at first.
    pub(crate) check_segments_since: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
