// SPDX-License-Identifier: Apache-2.0
//! The details of others in which somebody who was erased still stands: the note that came along with them from a form or a
//! file, also the one a merge keeps until it cannot be taken back any more, and what is written in a field of the project,
//! now or before. A person sent or wrote it, so a person decides.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::name::DeclName;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_people_api::{ContactId, Erased, MAX_STILL_NAMED, ToldBy};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _};

use super::{Called, Place, count_on};
use crate::people::fields::OWN;
use crate::tables::kinds::Subject;
use crate::tables::{fact, merge, person};

const PAGE: u64 = 1_000;

/// A detail that still says who they were, by the person whose page it is on. Its text stays where it is.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct StillTold {
    project: Uuid,
    contact: Uuid,
    /// The name of the field, or nothing for the note that came along with them.
    field: Option<String>,
}

/// Counts the details of others in a project that hold one of these names, addresses or logins, and gives the first of them.
pub(super) async fn look_for(
    txn: &Txn,
    place: Place,
    called: &Called,
    erased: &mut Erased,
) -> Result<(), DbErr> {
    if called.is_empty() {
        return Ok(());
    }
    // A field counts once for a person, however often its value was written.
    let mut found = in_notes(txn, place, called).await?;
    found.extend(in_merges(txn, place, called).await?);
    found.extend(in_fields(txn, place, called).await?);
    count_on(&mut erased.told.number, found.len());
    let room = MAX_STILL_NAMED.saturating_sub(erased.told.first.len());
    let first = found.into_iter().take(room).map(|one| ToldBy {
        project: ProjectId(one.project),
        contact: ContactId(one.contact),
        field: one.field.and_then(|name| DeclName::parse(name).ok()),
    });
    erased.told.first.extend(first);
    Ok(())
}

/// Whom these ids lead to, for those that lead to somebody.
async fn leads(txn: &Txn, place: Place, ids: Vec<Uuid>) -> Result<BTreeMap<Uuid, Uuid>, DbErr> {
    use person::Column as C;
    let led: Vec<(Uuid, Uuid)> = person::Entity::find()
        .select_only()
        .columns([C::ContactId, C::MergedInto])
        .filter(C::WorkspaceId.eq(place.workspace))
        .filter(C::ProjectId.eq(place.project))
        .filter(C::ContactId.is_in(ids))
        .filter(C::MergedInto.is_not_null())
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(led.into_iter().collect())
}

/// The note that another one took the place of in a merge. An undo brings it back.
async fn in_merges(txn: &Txn, place: Place, called: &Called) -> Result<BTreeSet<StillTold>, DbErr> {
    use merge::Column as C;
    let (mut after, mut found) = (Uuid::nil(), BTreeSet::new());
    loop {
        let page = merge::Entity::find()
            .filter(C::WorkspaceId.eq(place.workspace))
            .filter(C::ProjectId.eq(place.project))
            .filter(C::Subject.eq(Subject::Person))
            .filter(C::Gave.is_not_null())
            .filter(C::Id.gt(after))
            .order_by_asc(C::Id)
            .limit(PAGE)
            .all(txn.conn())
            .await?;
        let Some(last) = page.last() else {
            return Ok(found);
        };
        after = last.id;
        let kept = page.iter().filter(|merge| {
            let note = merge.gave.as_ref().and_then(|gave| gave.note.as_deref());
            note.is_some_and(|note| called.is_in(note))
        });
        let kept: Vec<Uuid> = kept.map(|merge| merge.stays).collect();
        let leads = leads(txn, place, kept.clone()).await?;
        found.extend(kept.into_iter().map(|contact| StillTold {
            project: place.project,
            contact: leads.get(&contact).copied().unwrap_or(contact),
            field: None,
        }));
    }
}

async fn in_notes(txn: &Txn, place: Place, called: &Called) -> Result<BTreeSet<StillTold>, DbErr> {
    use person::Column as C;
    let (mut after, mut found) = (Uuid::nil(), BTreeSet::new());
    loop {
        let page: Vec<(Uuid, Option<Uuid>, String)> = person::Entity::find()
            .select_only()
            .columns([C::ContactId, C::MergedInto, C::Note])
            .filter(C::WorkspaceId.eq(place.workspace))
            .filter(C::ProjectId.eq(place.project))
            .filter(C::Note.is_not_null())
            .filter(C::ContactId.gt(after))
            .order_by_asc(C::ContactId)
            .limit(PAGE)
            .into_tuple()
            .all(txn.conn())
            .await?;
        let Some((last, ..)) = page.last() else {
            return Ok(found);
        };
        after = *last;
        let theirs = page.into_iter().filter(|(_, _, note)| called.is_in(note));
        found.extend(theirs.map(|(contact, main, _)| StillTold {
            project: place.project,
            contact: main.unwrap_or(contact),
            field: None,
        }));
    }
}

async fn in_fields(txn: &Txn, place: Place, called: &Called) -> Result<BTreeSet<StillTold>, DbErr> {
    use fact::Column as C;
    let (mut after, mut found) = (Uuid::nil(), BTreeSet::new());
    loop {
        let page: Vec<(Uuid, Uuid, String, String)> = fact::Entity::find()
            .select_only()
            .columns([C::Id, C::SubjectId, C::Name, C::Text])
            .filter(C::WorkspaceId.eq(place.workspace))
            .filter(C::ProjectId.eq(place.project))
            .filter(C::Subject.eq(Subject::Person))
            .filter(C::Name.starts_with(OWN))
            .filter(C::Text.is_not_null())
            .filter(C::Id.gt(after))
            .order_by_asc(C::Id)
            .limit(PAGE)
            .into_tuple()
            .all(txn.conn())
            .await?;
        let Some((last, ..)) = page.last() else {
            return Ok(found);
        };
        after = *last;
        let theirs = page
            .into_iter()
            .filter(|(_, _, _, text)| called.is_in(text));
        let theirs: Vec<(Uuid, String)> = theirs.map(|(_, whose, name, _)| (whose, name)).collect();
        let ids = theirs.iter().map(|(whose, _)| *whose).collect();
        let leads = leads(txn, place, ids).await?;
        found.extend(theirs.into_iter().map(|(whose, name)| StillTold {
            project: place.project,
            contact: leads.get(&whose).copied().unwrap_or(whose),
            field: Some(name),
        }));
    }
}
