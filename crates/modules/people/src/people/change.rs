// SPDX-License-Identifier: Apache-2.0
//! The details of somebody change, or their address does.

use ever_pinler_core::problem::Problem;
use ever_pinler_mail_api::Address;
use ever_pinler_people_api::{
    Contact, ContactId, ContactPart, FillRule, MAX_ALSO, Source, SourceKind, UpdateContact,
    address_erased, address_taken, person_not_found, too_many_ids,
};

use super::known_facts::{Said, typed_by};
use super::whole::Whole;
use super::{Halt, People, site_of};
use crate::companies::NewPlace;
use crate::known::{self, Who};
use crate::tables::kinds::AddressState;

/// The refusal for the address of somebody who can still be put back. With another person it could not come back to them.
fn address_of_somebody_removed() -> Problem {
    let sentence = "This address belongs to somebody who was removed. Put them back, or wait until they are gone for good.";
    Problem::conflict("address_removed", sentence)
}

impl People<'_> {
    pub(crate) async fn update(&self, update: &UpdateContact) -> Result<Contact, Halt> {
        let mut given = update.check()?;
        let fields = self.fit(&mut given.changes).await?;
        let held = self.hold(update.contact).await?;
        let held = held.filter(|row| row.removed_at.is_none());
        let mut whole = self.whole(&held.ok_or_else(person_not_found)?).await?;
        let moves = given.address.as_ref();
        let moves = moves.filter(|(address, _)| whole.address().as_ref() != Some(address));
        if let Some((address, source)) = moves {
            self.may_move(&whole, address, source).await?;
        }
        self.add_fields(&fields.missing).await?;
        whole.hidden.retain(|key| !fields.missing.contains(key));

        let by_hand = typed_by(&update.actor, self.now());
        let said = Said {
            rule: FillRule::Overwrite,
            source: given.source.as_ref().unwrap_or(&by_hand),
            by: &update.actor,
            fields: &fields,
        };
        let mut parts = self.fill(&mut whole, given.changes, said).await?;
        if let Some((address, source)) = moves {
            self.move_to(&mut whole, address, source).await?;
            parts.push(ContactPart::Address);
        }
        if let Some(source) = &given.source {
            // An address somebody writes is the one of the person who stayed, and so is the place that gave it.
            let gave_address = given.address.is_some();
            let under = if gave_address {
                whole.person.contact_id
            } else {
                self.noted_under(&whole, update.contact.uuid()).await?
            };
            let noted = self.note_source(&mut whole, under, source, gave_address, &update.actor);
            if noted.await? {
                parts.push(ContactPart::Source);
            }
        }
        let new = NewPlace {
            parts: &parts,
            is_new: false,
            source: given.source.as_ref().unwrap_or(&by_hand),
            by: &update.actor,
        };
        self.find_workplace(&mut whole.person, new).await?;
        self.keep(whole, parts).await
    }

    /// Whether somebody may have this address: nobody else of the project has it, and nobody who had it was erased.
    async fn may_move(
        &self,
        whole: &Whole,
        address: &Address,
        source: &Source,
    ) -> Result<(), Halt> {
        let by_themselves = source.kind == SourceKind::SignedUp;
        let who = Who::Address(address);
        let behind = known::find(self.cx, self.txn, who, by_themselves).await?;
        // The same question for an address nobody has, or the time it takes would tell that another project knows it.
        let holder = self.read(&[ContactId(behind.id)]).await?;
        let holder = holder.first().map(|(_, holder)| &holder.person);
        let row = self.row(behind.id).await?;
        match holder {
            Some(holder) if holder.contact_id != whole.person.contact_id => {
                let id = ContactId(holder.contact_id);
                Err(address_taken(holder.name.as_deref(), id).into())
            }
            None if row.is_some() => Err(address_of_somebody_removed().into()),
            None if behind.erased => Err(address_erased().into()),
            None if whole.also.len() >= MAX_ALSO => Err(too_many_ids().into()),
            _ => Ok(()),
        }
    }

    /// The person keeps their id, and the id behind the new address leads to them from now on.
    async fn move_to(
        &self,
        whole: &mut Whole,
        address: &Address,
        source: &Source,
    ) -> Result<(), Halt> {
        let by_themselves = source.kind == SourceKind::SignedUp;
        let who = Who::Address(address);
        let behind = known::find_or_make(self.cx, self.txn, who, by_themselves).await?;
        self.part_sources_from_address(whole).await?;
        whole.person.address = Some(address.as_str().to_owned());
        whole.person.address_site = site_of(address);
        whole.person.address_state = AddressState::NotChecked;
        whole.person.address_checked_at = None;
        whole.person.told_by = None;
        if whole.is(behind.id) {
            return Ok(());
        }
        let mut lead = self.nobody_yet(behind.id, source.kind.into());
        lead.address.clone_from(&whole.person.address);
        lead.address_site.clone_from(&whole.person.address_site);
        lead.first_address.clone_from(&whole.person.address);
        lead.merged_into = Some(whole.person.contact_id);
        lead.joined_to = lead.merged_into;
        if !self.insert(lead.clone()).await? {
            return Err(Halt::Overtaken);
        }
        whole.also.push(lead);
        Ok(())
    }
}
