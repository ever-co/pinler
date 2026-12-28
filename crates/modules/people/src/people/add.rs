// SPDX-License-Identifier: Apache-2.0
//! Somebody is wanted in a project, known there or not.

use ever_pinler_db::DbErr;
use ever_pinler_mail_api::Address;
use ever_pinler_people_api::{
    Contact, ContactCreated, ContactId, ContactPart, ContactUpdated, FindOrCreate, FoundPerson,
    GivenPerson, Known, LookFor, SourceKind, address_erased,
};
use sea_orm::IntoActiveModel as _;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;

use super::fields::FieldsOfDetails;
use super::known_facts::Said;
use super::whole::Whole;
use super::{Halt, People, details, site_of, sources, who};
use crate::companies::NewPlace;
use crate::known::{self, Who};
use crate::tables::kinds::{self, AddressState, Basis};
use crate::tables::person::{self, OwnFields};

impl People<'_> {
    /// The person of this project with this address or login, or nothing.
    pub(crate) async fn find(&self, whom: &LookFor) -> Result<Option<Contact>, Halt> {
        let address;
        let who = match whom {
            LookFor::Address(written) => {
                let Ok(read) = written.read() else {
                    return Ok(None);
                };
                address = read;
                Who::Address(&address)
            }
            LookFor::Login { host, login } => Who::Login { host, login },
        };
        let behind = known::find(self.cx, self.txn, who, false).await?;
        let found = self.read(&[ContactId(behind.id)]).await?;
        Ok(found.first().map(|(_, whole)| whole.contact()))
    }

    /// The person with this address or login, made when this project does not know them. Nothing says whether another
    /// project does: the same statements run, and the answer is put together from the rows of this one.
    pub(crate) async fn find_or_create(&self, wanted: &FindOrCreate) -> Result<FoundPerson, Halt> {
        let mut given = wanted.check()?;
        let fields = self.fit(&mut given.profile).await?;
        let by_themselves = given.source.kind == SourceKind::SignedUp;
        let who = who(&given.whom);
        let behind = known::find_or_make(self.cx, self.txn, who, by_themselves).await?;
        if behind.erased && self.row(behind.id).await?.is_none() {
            return Err(address_erased().into());
        }
        self.add_fields(&fields.missing).await?;
        let new_here = self.make(behind.id, &given).await?;
        let held = self.hold(ContactId(behind.id)).await?;
        let mut held = held.ok_or(Halt::Overtaken)?;
        if held.removed_at.take().is_some() {
            self.write(held.clone()).await?;
        }
        let mut whole = self.whole(&held).await?;
        let source = given.source.clone();
        let parts = self.bring_up_to_date(&mut whole, behind.id, given, &fields, wanted);
        let parts = parts.await?;
        let new = NewPlace {
            parts: &parts,
            is_new: new_here,
            source: &source,
            by: &wanted.actor,
        };
        self.find_workplace(&mut whole.person, new).await?;
        if !new_here {
            let contact = self.keep(whole, parts).await?;
            return Ok(FoundPerson { contact, new_here });
        }
        let contact = self.store(whole).await?;
        let created = ContactCreated {
            contact_id: contact.id,
            project_id: self.project,
            source: wanted.source.kind,
        };
        self.emit(&created).await?;
        Ok(FoundPerson { contact, new_here })
    }

    /// Makes an empty row with nothing but what the person is known by, and says whether there was none.
    async fn make(&self, id: Uuid, given: &GivenPerson) -> Result<bool, DbErr> {
        let mut row = self.nobody_yet(id, given.source.kind.into());
        match &given.whom {
            Known::Address(address) => {
                row.address = Some(address.as_str().to_owned());
                row.address_site = site_of(address);
                row.first_address.clone_from(&row.address);
            }
            Known::Elsewhere(person) => {
                row.host = Some(person.host.clone());
                row.login = Some(person.login.clone());
                row.link = Some(person.link.clone());
            }
        }
        self.insert(row).await
    }

    /// Adds a row when this project has none with its id, and says whether it did.
    pub(super) async fn insert(&self, row: person::Model) -> Result<bool, DbErr> {
        let once = OnConflict::new().do_nothing().to_owned();
        let added = person::Entity::insert(row.into_active_model().reset_all())
            .on_conflict(once)
            .exec_without_returning(self.txn.conn())
            .await?;
        Ok(added == 1)
    }

    /// A row about which nothing is known. The database wants an address or a login in it.
    pub(super) fn nobody_yet(&self, id: Uuid, source: kinds::SourceKind) -> person::Model {
        let now = self.now();
        person::Model {
            workspace_id: self.workspace(),
            project_id: self.project.uuid(),
            contact_id: id,
            address: None,
            address_site: None,
            first_address: None,
            host: None,
            login: None,
            link: None,
            name: None,
            first_name: None,
            last_name: None,
            name_form: None,
            company: None,
            company_id: None,
            company_since: None,
            phone: None,
            country: None,
            language: None,
            time_zone: None,
            note: None,
            own_fields: OwnFields::default(),
            basis: Basis::None,
            source_kind: source,
            source_count: 0,
            address_state: AddressState::NotChecked,
            address_checked_at: None,
            test: false,
            internal: false,
            example: false,
            search_form: String::new(),
            last_heard_at: None,
            last_written_at: None,
            told_by: None,
            merged_into: None,
            joined_to: None,
            removed_at: None,
            check_segments_since: None,
            created_at: now,
            updated_at: now,
        }
    }

    async fn bring_up_to_date(
        &self,
        whole: &mut Whole,
        given_for: Uuid,
        given: GivenPerson,
        fields: &FieldsOfDetails,
        wanted: &FindOrCreate,
    ) -> Result<Vec<ContactPart>, Halt> {
        let said = Said {
            rule: wanted.fill,
            source: &given.source,
            by: &wanted.actor,
            fields,
        };
        let mut parts = self.fill(whole, given.profile, said).await?;
        // Somebody whose address went away can be known by it still. Then it comes back.
        let address = match &given.whom {
            Known::Address(address) => Some(address),
            Known::Elsewhere(_) => None,
        };
        if let Some(address) = address
            && whole.person.address.is_none()
        {
            whole.person.address = Some(address.as_str().to_owned());
            whole.person.address_site = site_of(address);
            parts.push(ContactPart::Address);
        }
        let has_it = |row: &person::Model| {
            address.is_some() && row.address.as_deref() == address.map(Address::as_str)
        };
        let mut under = self.noted_under(whole, given_for).await?;
        if has_it(&whole.person) && !whole.row(under).is_some_and(has_it) {
            under = whole.person.contact_id;
        }
        let gave_address = whole.row(under).is_some_and(has_it);
        let noted = self.note_source(whole, under, &given.source, gave_address, &wanted.actor);
        if noted.await? {
            parts.push(ContactPart::Source);
        }
        Ok(parts)
    }

    /// Keeps the row of somebody when these parts of them changed, and tells it. Without a change nothing is written.
    pub(super) async fn keep(
        &self,
        whole: Whole,
        parts: Vec<ContactPart>,
    ) -> Result<Contact, Halt> {
        if parts.is_empty() {
            return Ok(whole.contact());
        }
        let contact = self.store(whole).await?;
        let updated = ContactUpdated {
            contact_id: contact.id,
            project_id: self.project,
            parts,
        };
        self.emit(&updated).await?;
        Ok(contact)
    }

    /// Writes the row of somebody, with everything in it that follows from their details and their places.
    pub(crate) async fn store(&self, mut whole: Whole) -> Result<Contact, DbErr> {
        let now = self.now();
        let places = whole.places();
        sources::copy(&mut whole.person, &places, now.date());
        whole.person.search_form = details::search_form(&whole.person, &whole.also);
        whole.person.updated_at = now;
        self.write(whole.person.clone()).await?;
        Ok(whole.contact())
    }
}
