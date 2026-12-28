// SPDX-License-Identifier: Apache-2.0
//! Under which ids and addresses a project knows somebody, for a "never again" that holds for all of them.
//!
//! It reads the rows as they are. Somebody the project removed can be put back for some time, and what they said before
//! still holds then, so they count here.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_mail_api::Address;
use ever_pinler_people_api::{ContactId, KnownBy, WhoIs};
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, QueryOrder as _};

use super::{Halt, People};
use crate::known;
use crate::tables::person;

impl People<'_> {
    /// One answer for each question, in their order.
    pub(crate) async fn known_by(&self, asked: &[WhoIs]) -> Answer<Vec<KnownBy>> {
        let known = Halt::answer(self.names_of(asked).await)?;
        // Nothing refuses this question.
        known.map_err(|refused| CallError::permanent("refused", refused.message))
    }

    async fn names_of(&self, asked: &[WhoIs]) -> Result<Vec<KnownBy>, Halt> {
        let addresses = asked.iter().filter_map(WhoIs::address).collect();
        let behind = known::find_addresses(self.cx, self.txn, &addresses).await?;
        let id_of = |who: &WhoIs| match who {
            WhoIs::Contact(id) => Some(id.uuid()),
            WhoIs::Address(_) => behind.get(&who.address()?).copied(),
        };
        // An address nobody knows asks for an id nobody has. So it is the same statement as for one that another project
        // knows.
        let ids = asked.iter().map(|who| id_of(who).unwrap_or_default());
        let leads = self.people_behind(ids.collect()).await?;
        let people = self.rows_of(leads.values().copied().collect()).await?;
        let one = |who: &WhoIs| {
            let person = *leads.get(&id_of(who)?)?;
            Some(names(person, people.get(&person)?))
        };
        let known = asked.iter();
        let known = known.map(|who| one(who).unwrap_or_else(|| KnownBy::nobody(who)));
        Ok(known.collect())
    }

    /// The person each of these ids leads to, for those the project knows.
    async fn people_behind(&self, ids: Vec<Uuid>) -> Result<BTreeMap<Uuid, Uuid>, DbErr> {
        let rows = person::Entity::find()
            .filter(self.persons().add(person::Column::ContactId.is_in(ids)))
            .all(self.txn.conn())
            .await?;
        let leads = rows.iter().map(|row| (row.contact_id, person_of(row)));
        Ok(leads.collect())
    }

    /// Every row of these people, the oldest first.
    async fn rows_of(
        &self,
        people: BTreeSet<Uuid>,
    ) -> Result<BTreeMap<Uuid, Vec<person::Model>>, DbErr> {
        use person::Column as C;
        let theirs = Condition::any()
            .add(C::ContactId.is_in(people.iter().copied()))
            .add(C::MergedInto.is_in(people.iter().copied()));
        let rows = person::Entity::find()
            .filter(self.persons().add(theirs))
            .order_by_asc(C::CreatedAt)
            .order_by_asc(C::ContactId)
            .all(self.txn.conn())
            .await?;
        let mut found: BTreeMap<Uuid, Vec<person::Model>> = BTreeMap::new();
        for row in rows {
            found.entry(person_of(&row)).or_default().push(row);
        }
        Ok(found)
    }
}

fn person_of(row: &person::Model) -> Uuid {
    row.merged_into.unwrap_or(row.contact_id)
}

/// Everything the rows of one person know them by.
fn names(person: Uuid, rows: &[person::Model]) -> KnownBy {
    let now = rows.iter().find(|row| row.contact_id == person);
    let read = |text: &String| Address::parse(text).ok();
    let before = rows.iter().rev();
    let before = before.flat_map(|row| row.address.iter().chain(&row.first_address));
    let others = rows.iter().filter(|row| row.contact_id != person);
    let known = KnownBy {
        contact: Some(ContactId(person)),
        also: others.map(|row| ContactId(row.contact_id)).collect(),
        address: now.and_then(|row| row.address.as_ref()).and_then(read),
        addresses: Vec::new(),
        example: now.is_some_and(|row| row.example),
    };
    known.with_addresses(before.filter_map(read))
}
