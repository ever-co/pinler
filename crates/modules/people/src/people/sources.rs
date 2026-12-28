// SPDX-License-Identifier: Apache-2.0
//! Where somebody comes from. Every place is kept, because it decides who may write to them.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_db::DbErr;
use ever_pinler_people_api as api;
use ever_pinler_people_api::{
    ContactId, ContactPart, KnownSource, Profile, Source, UpdateContact, WrittenAddress,
    person_not_found,
};
use sea_orm::entity::prelude::*;
use sea_orm::{IntoActiveModel as _, QueryOrder as _, QuerySelect as _};
use time::{Date, Duration};

use super::whole::Whole;
use super::{Halt, People, kept};
use crate::tables::kinds::{Basis, Subject};
use crate::tables::person;
use crate::tables::source::{self, By};

/// How many places one id of somebody keeps, and a company.
const MOST: usize = 50;

/// How many places that were struck one id of somebody keeps.
const MOST_STRUCK: u64 = 50;

/// The longest reason why a place is wrong, in characters.
const WHY_LENGTH: usize = 500;

/// How long an address stays that a page or a tool gave, before its owner was told where it is from.
const UNTOLD: Duration = Duration::days(30);

/// A place as other modules read it.
pub(crate) fn known(row: &source::Model) -> KnownSource {
    KnownSource {
        source: Source {
            kind: row.kind.into(),
            place: row.place.clone(),
            host: row.host.clone(),
            at: row.read_at,
            basis: row.basis.into(),
            allows_mail: row.allows_mail.into(),
        },
        brought_address: row.gave_address,
    }
}

/// Writes on the row what the places say together, so that a list can filter and sort by it.
pub(super) fn copy(person: &mut person::Model, sources: &[source::Model], today: Date) {
    let grounds = sources.iter().map(|one| api::Basis::from(one.basis));
    person.basis = grounds.min().map_or(Basis::None, Basis::from);
    if let Some(first) = sources.first() {
        person.source_kind = first.kind;
    }
    person.source_count = i32::try_from(sources.len()).unwrap_or(i32::MAX);
    person.told_by = told_by(person, sources, today);
}

/// Until when somebody has to be told that their address is here: while every place that gave it only read it somewhere,
/// and nobody told them yet. A day that is known stays, with one more such place and when the last one was struck.
fn told_by(person: &person::Model, sources: &[source::Model], today: Date) -> Option<Date> {
    person.address.as_ref()?;
    let gave: Vec<&source::Model> = sources.iter().filter(|one| one.gave_address).collect();
    let was_read = |one: &&source::Model| {
        api::SourceKind::from(one.kind).names_a_site() && one.told_at.is_none()
    };
    if gave.is_empty() {
        return person.told_by;
    }
    if !gave.iter().all(was_read) {
        return None;
    }
    person.told_by.or_else(|| today.checked_add(UNTOLD))
}

/// Within this time the same words are the same place, told twice because an answer got lost.
const TOLD_TWICE: Duration = Duration::minutes(1);

/// Whether both say the same about the same moment.
fn is_same(one: &source::Model, other: &source::Model) -> bool {
    let (one, mut other) = (known(one), known(other));
    if (one.source.at - other.source.at).abs() < TOLD_TWICE {
        other.source.at = one.source.at;
    }
    one == other
}

fn source_not_found() -> Halt {
    Problem::not_found("Source was not found.").into()
}

fn check_reason(message: &str) -> Halt {
    let path = "why".to_owned();
    let message = message.to_owned();
    let errors = vec![FieldProblem { path, message }];
    Problem::invalid("Say why this source is wrong.", errors).into()
}

fn link_of(place: &str) -> Option<String> {
    let is_link = place.starts_with("https://") || place.starts_with("http://");
    is_link.then(|| place.to_owned())
}

impl People<'_> {
    /// The places of somebody that were struck, under each of their ids, the oldest first.
    pub(crate) async fn struck_of(&self, whole: &Whole) -> Result<Vec<source::Model>, DbErr> {
        let struck = self
            .sources()
            .add(source::Column::SubjectId.is_in(whole.ids()))
            .add(source::Column::StruckAt.is_not_null());
        source::Entity::find()
            .filter(struck)
            .order_by_asc(source::Column::ReadAt)
            .order_by_asc(source::Column::Id)
            .all(self.txn.conn())
            .await
    }

    /// Notes one more place somebody comes from. Unless the caller says otherwise it is where their address is from, when
    /// they have one.
    pub(crate) async fn add_source(
        &self,
        contact: ContactId,
        source: Source,
        gave_address: Option<bool>,
        actor: Actor,
    ) -> Result<(), Halt> {
        // Somebody else may be giving them another address, and this is not to bring the old one back.
        let held = self.hold(contact).await?;
        let held = held.filter(|row| row.removed_at.is_none());
        let mut whole = self.whole(&held.ok_or_else(person_not_found)?).await?;
        let under = self.noted_under(&whole, contact.uuid()).await?;
        let address = whole.row(under).and_then(|row| row.address.clone());
        let address = address.filter(|_| gave_address.unwrap_or(true));
        let gave_address = address.is_some();
        // Whether the address may come from there is asked here. It is theirs already, so nothing else about it changes.
        let update = UpdateContact {
            project: self.project,
            contact,
            changes: Profile::default(),
            address: address.map(WrittenAddress),
            source: Some(source),
            actor,
        };
        let Some(source) = update.check()?.source else {
            return Ok(());
        };
        let noted = self.note_source(&mut whole, under, &source, gave_address, &update.actor);
        let parts = noted.await?.then_some(ContactPart::Source);
        self.keep(whole, parts.into_iter().collect())
            .await
            .map(drop)
    }

    /// Under which id of somebody a place is noted that was given for this one: under this one, so that whoever was merged
    /// by mistake takes it along again. An id that only came with another address never had a place of its own, and
    /// leads to the one it came to.
    pub(super) async fn noted_under(&self, whole: &Whole, given_for: Uuid) -> Result<Uuid, DbErr> {
        let mut id = given_for;
        while let Some(to) = whole
            .row(id)
            .and_then(|row| row.joined_to.or(row.merged_into))
        {
            let own = self.sources().add(source::Column::SubjectId.eq(id));
            if source::Entity::find()
                .filter(own)
                .exists(self.txn.conn())
                .await?
            {
                break;
            }
            id = to;
        }
        Ok(id)
    }

    /// Strikes a place that was wrong. It stays readable with the reason, and from now on nothing follows from it.
    pub(crate) async fn strike(&self, source: Uuid, why: &str) -> Result<ContactId, Halt> {
        use source::Column as C;
        let why = why.trim();
        if why.is_empty() {
            return Err(check_reason("must say in some words what is wrong"));
        }
        if why.chars().count() > WHY_LENGTH {
            return Err(check_reason("must be at most 500 characters"));
        }
        let one = || self.sources().add(C::Id.eq(source));
        let found = source::Entity::find().filter(one());
        let found = found.one(self.txn.conn()).await?;
        let found = found.ok_or_else(source_not_found)?;
        let held = self.hold(ContactId(found.subject_id)).await?;
        let held = held.filter(|row| row.removed_at.is_none());
        let held = held.ok_or_else(source_not_found)?;
        let struck = source::Entity::update_many()
            .col_expr(C::StruckAt, Expr::value(self.now()))
            .col_expr(C::StruckWhy, Expr::value(why))
            .filter(one().add(C::StruckAt.is_null()))
            .exec_with_returning(self.txn.conn())
            .await?;
        let mut whole = self.whole(&held).await?;
        // Whoever struck it before said why, and that stays.
        let Some(struck) = struck.first() else {
            return Ok(ContactId(whole.person.contact_id));
        };
        self.drop_oldest_struck(struck.subject_id).await?;
        let speaks = |place: &source::Model| whole.speaks_for_address(place);
        let was_the_last = speaks(struck) && !whole.sources.iter().any(speaks);
        if was_the_last && struck.told_at.is_none() && whole.person.told_by.is_none() {
            // That they gave it themselves was wrong, so they have to be told as well.
            whole.person.told_by = self.now().date().checked_add(UNTOLD);
        }
        let contact = self.keep(whole, vec![ContactPart::Source]).await?;
        Ok(contact.id)
    }

    /// Of too many struck places the one that was struck first goes.
    async fn drop_oldest_struck(&self, subject: Uuid) -> Result<(), DbErr> {
        use source::Column as C;
        let struck = self
            .sources()
            .add(C::SubjectId.eq(subject))
            .add(C::StruckAt.is_not_null());
        let many: Vec<Uuid> = source::Entity::find()
            .select_only()
            .column(C::Id)
            .filter(struck)
            .order_by_desc(C::StruckAt)
            .order_by_desc(C::Id)
            .offset(MOST_STRUCK)
            .into_tuple()
            .all(self.txn.conn())
            .await?;
        if many.is_empty() {
            return Ok(());
        }
        source::Entity::delete_many()
            .filter(self.sources().add(C::Id.is_in(many)))
            .exec(self.txn.conn())
            .await?;
        Ok(())
    }

    /// Writes down where somebody comes from, once under each of their ids, and says whether that was new.
    pub(super) async fn note_source(
        &self,
        whole: &mut Whole,
        under: Uuid,
        source: &Source,
        gave_address: bool,
        by: &Actor,
    ) -> Result<bool, DbErr> {
        let row = self.a_place(Subject::Person, under, source, gave_address, by);
        let mut own = whole.sources.iter().filter(|one| one.subject_id == under);
        if own.any(|one| is_same(one, &row)) {
            return Ok(false);
        }
        self.add_place(&mut whole.sources, row).await?;
        Ok(true)
    }

    /// Writes down where a company comes from, once.
    pub(crate) async fn note_place_of_company(
        &self,
        company: Uuid,
        places: &mut Vec<source::Model>,
        source: &Source,
        by: &Actor,
    ) -> Result<(), DbErr> {
        let row = self.a_place(Subject::Company, company, source, false, by);
        if places.iter().any(|one| is_same(one, &row)) {
            return Ok(());
        }
        self.add_place(places, row).await
    }

    fn a_place(
        &self,
        subject: Subject,
        id: Uuid,
        source: &Source,
        gave_address: bool,
        by: &Actor,
    ) -> source::Model {
        source::Model {
            workspace_id: self.workspace(),
            id: self.cx.ids().next(),
            project_id: self.project.uuid(),
            subject,
            subject_id: id,
            kind: source.kind.into(),
            host: source.host.clone(),
            place: source.place.clone(),
            link: link_of(&source.place),
            basis: source.basis.into(),
            allows_mail: source.allows_mail.into(),
            gave_address,
            run_id: None,
            read_at: kept(source.at),
            noted_by: By(by.clone()),
            told_at: None,
            struck_at: None,
            struck_why: None,
        }
    }

    /// Adds a place to those of its person or company. Of too many the oldest that gave no address goes first.
    async fn add_place(
        &self,
        places: &mut Vec<source::Model>,
        row: source::Model,
    ) -> Result<(), DbErr> {
        let id = row.subject_id;
        let new = row.clone().into_active_model().reset_all();
        source::Entity::insert(new)
            .exec_without_returning(self.txn.conn())
            .await?;
        places.push(row);
        places.sort_by_key(|one| one.read_at);
        let own = || places.iter().filter(|one| one.subject_id == id);
        if own().count() <= MOST {
            return Ok(());
        }
        let oldest = own().find(|one| !one.gave_address).or_else(|| own().next());
        let Some(oldest) = oldest.map(|one| one.id) else {
            return Ok(());
        };
        source::Entity::delete_many()
            .filter(source::Column::WorkspaceId.eq(self.workspace()))
            .filter(source::Column::ProjectId.eq(self.project.uuid()))
            .filter(source::Column::Id.eq(oldest))
            .exec(self.txn.conn())
            .await?;
        places.retain(|one| one.id != oldest);
        Ok(())
    }

    /// From now on none of the places so far speaks for the address.
    pub(super) async fn part_sources_from_address(&self, whole: &mut Whole) -> Result<(), DbErr> {
        let own = source::Column::SubjectId.eq(whole.person.contact_id);
        source::Entity::update_many()
            .col_expr(source::Column::GaveAddress, Expr::value(false))
            .filter(self.sources().add(own))
            .exec(self.txn.conn())
            .await?;
        let id = whole.person.contact_id;
        let own = whole.sources.iter_mut().filter(|one| one.subject_id == id);
        own.for_each(|one| one.gave_address = false);
        Ok(())
    }
}
