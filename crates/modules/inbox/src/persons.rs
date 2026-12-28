// SPDX-License-Identifier: Apache-2.0
//! Who somebody is in a project, as the module that keeps the people knows it. It is asked in the transaction that writes,
//! so that nobody is written about who was erased before. Without that module nobody is known, and nobody is gone.
//!
//! Only ids are taken from its answers. An address of a person never gets into a table from here.

use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::ContactId;
use ever_pinler_db::TenantTxn;
use ever_pinler_mail_api::Address;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{AskKnownBy, Contacts, KnownBy, WhoIs};
use ever_pinler_projects_api::ProjectId;

use crate::addresses::if_there;

/// Somebody in a project, under every id they have there. After two people became one, a message still names the older id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Somebody {
    pub(crate) project: ProjectId,
    /// Never empty, the id of now first.
    pub(crate) ids: Vec<ContactId>,
}

/// The transaction and the call in which this module asks who somebody is.
#[derive(Clone, Copy)]
pub(crate) struct Persons<'a> {
    pub(crate) cx: &'a ModuleContext,
    pub(crate) call: &'a Call,
    pub(crate) txn: &'a TenantTxn,
}

impl Persons<'_> {
    async fn known(self, project: ProjectId, who: Vec<WhoIs>) -> Answer<Option<Vec<KnownBy>>> {
        let Some(people) = if_there::<dyn Contacts>(self.cx, self.call).await? else {
            return Ok(None);
        };
        let asked = AskKnownBy { project, who };
        let known = people.known_by_here(self.call, self.txn, asked).await?;
        Ok(Some(known))
    }

    /// Whether the project knows this person. It does not know somebody who was erased.
    pub(crate) async fn is_there(self, project: ProjectId, contact: ContactId) -> Answer<bool> {
        let known = self.known(project, vec![WhoIs::Contact(contact)]).await?;
        Ok(known.is_none_or(|known| known.iter().any(|one| one.contact.is_some())))
    }

    /// Who the project knows by this address.
    pub(crate) async fn with_address(
        self,
        project: ProjectId,
        address: &Address,
    ) -> Answer<Option<Somebody>> {
        let known = self.known(project, vec![WhoIs::Address(address.clone())]);
        let known = known.await?.unwrap_or_default().pop();
        let ids = known.map_or_else(Vec::new, |one| ids_of(one, None));
        Ok((!ids.is_empty()).then_some(Somebody { project, ids }))
    }

    /// Each of these people of one project under every id they have, in the same order.
    pub(crate) async fn every_id(
        self,
        project: ProjectId,
        contacts: &[ContactId],
    ) -> Answer<Vec<Somebody>> {
        let who = contacts.iter().copied().map(WhoIs::Contact).collect();
        let mut known = self.known(project, who).await?.unwrap_or_default();
        known.resize_with(contacts.len(), KnownBy::default);
        let known = known.into_iter().zip(contacts);
        Ok(known
            .map(|(one, asked)| Somebody {
                project,
                ids: ids_of(one, Some(*asked)),
            })
            .collect())
    }
}

/// Every id of somebody, and the one they were asked for by.
fn ids_of(known: KnownBy, asked: Option<ContactId>) -> Vec<ContactId> {
    let mut ids: Vec<ContactId> = Vec::new();
    for id in known.contact.into_iter().chain(known.also).chain(asked) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}
