// SPDX-License-Identifier: Apache-2.0
//! The visit in which somebody agreed or left, beside its row in [`super::consent_event`]. It is about a person, so it goes
//! when they are erased, and the ids and moments of the event stay.

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "subscribers_consent_details")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) event_id: Uuid,
    pub(crate) contact_id: Uuid,
    pub(crate) ip: Option<String>,
    pub(crate) user_agent: Option<String>,
    /// The page they were on, without what stands behind its `?`: that part can hold an address or a name.
    pub(crate) page_host: Option<String>,
    pub(crate) page_path: Option<String>,
    /// The host of the page before.
    pub(crate) came_from: Option<String>,
    /// The marks of the link that led them there, by their name.
    pub(crate) marks: Json,
    pub(crate) country: Option<String>,
    /// What they wrote into a form and the project already knew otherwise. Nobody rewrites a person through a form.
    pub(crate) submitted: Json,
    /// Why, in their own words or in those of whoever did it for them.
    pub(crate) reason: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
