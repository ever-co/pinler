// SPDX-License-Identifier: Apache-2.0
//! Whether somebody may be written to.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::record::RecordRef;
use ever_pinler_delivery_api::{Addressee, Block, BlockReason, EntryId, Level, Standing};
use ever_pinler_mail_api::Address;
use ever_pinler_people_api::{KnownBy, WhoIs};
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _};

use super::marks::{Mark, Marks, Name};
use super::shared::is_shared;
use super::{AT_ONCE, DoNotWrite, Halt, Place, Somebody, level_of};
use crate::tables::kinds::EntryReason;
use crate::tables::{block, block_mark};

/// The entries, by each mark they are found by.
type Found = BTreeMap<Mark, Vec<block::Model>>;

/// The marks somebody may stand on the list with.
#[derive(Debug, Default)]
struct Sought {
    /// Of the address a mail to them goes to.
    address: Vec<Mark>,
    /// Of every address and every id they have or had.
    person: Vec<Mark>,
    /// Of the domain of that address and of each one above it.
    companies: Vec<Mark>,
}

impl Somebody {
    /// Whoever an addressee is.
    pub(crate) fn who(addressee: &Addressee) -> Option<WhoIs> {
        match addressee {
            Addressee::Contact(id) => Some(WhoIs::Contact(*id)),
            Addressee::Address(written) => written.read().ok().map(WhoIs::Address),
        }
    }

    /// Where a mail to them goes: the address that was asked for, or the one they have now.
    fn address(&self) -> Option<Address> {
        match &self.who {
            Some(who @ WhoIs::Address(_)) => who.address(),
            Some(WhoIs::Contact(_)) => self.known.address.clone(),
            None => None,
        }
    }

    fn sought(&self, marks: &Marks) -> Sought {
        let address = self.address();
        let address = address.as_ref();
        let of_address = |address: &Address| marks.every(&Name::Address(address));
        let companies = address.map_or_default(domains_of);
        let companies = companies.into_iter();
        Sought {
            address: address.map_or_default(of_address),
            person: self.marks(marks),
            companies: companies
                .flat_map(|domain| marks.every(&Name::Company(domain)))
                .collect(),
        }
    }

    /// The marks of every address and every id they have or had, and of the address that was asked for.
    pub(super) fn marks(&self, marks: &Marks) -> Vec<Mark> {
        let asked = self.address();
        let mut names: Vec<Name<'_>> = names_of(&self.known);
        names.extend(asked.iter().map(Name::Address));
        let found: BTreeSet<Mark> = names.iter().flat_map(|name| marks.every(name)).collect();
        found.into_iter().collect()
    }
}

/// Every address and every id of a person, the address of now first.
pub(super) fn names_of(known: &KnownBy) -> Vec<Name<'_>> {
    let addresses = known.addresses.iter().map(Name::Address);
    let ids = known.contact.iter().chain(&known.also);
    let ids = ids.map(|id| Name::Contact(*id));
    addresses.chain(ids).collect()
}

/// The domain of an address and every one above it, so that a company is found by its own.
pub(super) fn domains_of(address: &Address) -> Vec<&str> {
    let mut domains = Vec::new();
    let mut rest = address.domain();
    while let Some((_, above)) = rest.split_once('.') {
        domains.push(rest);
        rest = above;
    }
    domains
}

impl DoNotWrite<'_> {
    /// For each of these people, in their order, everything that speaks against writing to them from this place.
    pub(crate) async fn standings(
        &self,
        place: Place,
        people: Vec<(Addressee, Somebody)>,
    ) -> Result<Vec<Standing>, Halt> {
        let marks = Marks::find(self.cx, self.txn).await?;
        let sought = people.iter().map(|(_, somebody)| match &marks {
            Some(marks) => somebody.sought(marks),
            None => Sought::default(),
        });
        let sought: Vec<Sought> = sought.collect();
        let every = sought
            .iter()
            .flat_map(|one| one.person.iter().chain(&one.companies));
        let found = self.found_by(place, every.cloned().collect()).await?;
        let leaves_out = self.leaves_out_shared(place.project).await?;
        let mut standings = Vec::with_capacity(people.len());
        for ((addressee, somebody), sought) in people.into_iter().zip(sought) {
            let mut blocks = said_to(place, &sought.entries(&found));
            blocks.extend(beside_the_list(&somebody, leaves_out)?);
            standings.push(Standing::of(addressee, blocks));
        }
        Ok(standings)
    }

    /// The entries that hold in this place, by the marks they are found by.
    pub(super) async fn found_by(
        &self,
        place: Place,
        marks: BTreeSet<Mark>,
    ) -> Result<Found, DbErr> {
        use block_mark::Column as C;
        let marks: Vec<Mark> = marks.into_iter().collect();
        let mut leads: Vec<(Mark, Uuid)> = Vec::new();
        for some in marks.chunks(AT_ONCE) {
            let of_some = block_mark::Entity::find()
                .select_only()
                .columns([C::Mark, C::BlockId])
                .filter(C::WorkspaceId.eq(self.txn.scope().workspace().uuid()))
                .filter(C::Mark.is_in(some.iter().cloned()));
            leads.extend(of_some.into_tuple().all(self.txn.conn()).await?);
        }
        if leads.is_empty() {
            return Ok(Found::new());
        }
        let ids: BTreeSet<Uuid> = leads.iter().map(|(_, id)| *id).collect();
        let ids: Vec<Uuid> = ids.into_iter().collect();
        let hold = self.that_hold_in(place).await?;
        let mut rows = BTreeMap::new();
        for some in ids.chunks(AT_ONCE) {
            let some = hold
                .clone()
                .add(block::Column::Id.is_in(some.iter().copied()));
            let found = block::Entity::find()
                .filter(some)
                .order_by_asc(block::Column::Id)
                .all(self.txn.conn())
                .await?;
            rows.extend(found.into_iter().map(|row| (row.id, row)));
        }
        let mut found = Found::new();
        for (mark, id) in leads {
            if let Some(row) = rows.get(&id) {
                found.entry(mark).or_default().push(row.clone());
            }
        }
        Ok(found)
    }
}

impl Sought {
    /// What stands against them: about themselves, about the address a mail goes to, and about their company.
    fn entries<'f>(&self, found: &'f Found) -> Vec<&'f block::Model> {
        let of = |marks: &[Mark]| {
            let rows = marks.iter().filter_map(|mark| found.get(mark)).flatten();
            rows.collect::<Vec<_>>()
        };
        let is_dead = |row: &block::Model| row.reason == EntryReason::HardBounce;
        let person = of(&self.person).into_iter();
        let person = person.filter(|row| !row.company && !is_dead(row));
        let address = of(&self.address).into_iter().filter(|row| is_dead(row));
        let companies = of(&self.companies).into_iter().filter(|row| row.company);
        let every = person.chain(address).chain(companies);
        let every: BTreeMap<Uuid, &block::Model> = every.map(|row| (row.id, row)).collect();
        let mut entries: Vec<&block::Model> = every.into_values().collect();
        entries.sort_by_key(|row| (row.noted_at, row.id));
        entries
    }
}

/// What a project reads of these rows, which are in the order they were noted.
fn said_to(place: Place, rows: &[&block::Model]) -> Vec<Block> {
    let own = place.project.uuid();
    let said = rows.iter().map(|row| {
        let mut plain = Block::plain(level_of(row), api_reason(row));
        plain.company = row.company;
        if row.project_id != own {
            return plain;
        }
        let first = rows.iter().find(|other| is_same_entry(other, row));
        Block {
            here: true,
            // The id of an entry says when it was made, so nobody gets the one of another project.
            entry: first
                .filter(|first| first.project_id == own)
                .map(|first| EntryId(first.id)),
            since: row.happened_at,
            because: row.because.as_deref().and_then(RecordRef::read),
            ..plain
        }
    });
    said.collect()
}

fn api_reason(row: &block::Model) -> BlockReason {
    BlockReason::from(ever_pinler_delivery_api::EntryReason::from(row.reason))
}

/// Whether two rows are two causes of one entry.
pub(super) fn is_same_entry(one: &block::Model, other: &block::Model) -> bool {
    let of = |row: &block::Model| (row.level, row.audience_id, row.reason);
    of(one) == of(other) && one.mark == other.mark
}

/// What stands on no list and speaks against it as well.
fn beside_the_list(somebody: &Somebody, leaves_out_shared: bool) -> Result<Vec<Block>, DbErr> {
    let plain = |reason| Block::plain(Level::Project, reason);
    let mut blocks = Vec::new();
    if somebody.known.example {
        blocks.push(plain(BlockReason::Example));
    }
    let Some(address) = somebody.address() else {
        blocks.push(plain(BlockReason::NoAddress));
        return Ok(blocks);
    };
    if leaves_out_shared && is_shared(&address)? {
        blocks.push(plain(BlockReason::SharedAddress));
    }
    Ok(blocks)
}
