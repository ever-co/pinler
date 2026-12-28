// SPDX-License-Identifier: Apache-2.0
//! The companies somebody who is erased leaves behind. A lost customer cannot be brought back, so only two kinds of company
//! go with them, and only when nobody else belongs to it and nothing was written about it: one that has the name of the
//! person, and one without a name that came with the addresses of the people there. Every other one stays, and when its name
//! or its site may still say who it was, whoever erases is told to look at it.

use std::collections::BTreeMap;

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_people_api::{CompanyId, Erased, GoneCompany, StillNamed};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _};

use super::names::{Carries, Spelled};
use super::{Place, Trace};
use crate::companies::words::at_or_above;
use crate::tables::company::{self, Column as C};
use crate::tables::kinds::Subject;
use crate::tables::{duplicate, fact, note, person, position, source, tagged};

const PAGE: u64 = 1_000;

/// A company that goes with somebody, or that may still say who they were.
#[derive(Debug)]
struct Found {
    /// Its name, or its site when it has none.
    name: String,
    goes: bool,
    carries: bool,
}

/// Removes the companies of a project that go with somebody, after everything else about them went. It notes which went,
/// and which of the others may still carry the name.
pub(super) async fn let_go(
    txn: &Txn,
    place: Place,
    trace: &Trace,
    names: &Spelled,
    erased: &mut Erased,
) -> Result<(), DbErr> {
    let mut found = came_with(txn, place, trace).await?;
    carry(txn, place, names, &mut found).await?;
    // Always in the order of their ids, so that two erases wait for each other.
    let project = ProjectId(place.project);
    for (company, found) in found {
        if found.goes && forget(txn, place, company).await? {
            let name = found.name;
            erased.gone.push(GoneCompany { project, name });
        } else if found.carries {
            erased.still_named.push(StillNamed {
                project,
                company: CompanyId(company),
                carries: found.name,
            });
        }
    }
    Ok(())
}

fn here(place: Place) -> Condition {
    Condition::all()
        .add(C::WorkspaceId.eq(place.workspace))
        .add(C::ProjectId.eq(place.project))
}

/// The companies without a name where they worked, or whose site is behind an address they had, when nobody asked for them
/// otherwise.
async fn came_with(txn: &Txn, place: Place, trace: &Trace) -> Result<BTreeMap<Uuid, Found>, DbErr> {
    let sites = trace.sites.iter().flat_map(|site| at_or_above(site));
    let which = Condition::any()
        .add(C::Id.is_in(trace.companies.iter().copied()))
        .add(C::Site.is_in(sites));
    let bare: Vec<(Uuid, String)> = company::Entity::find()
        .select_only()
        .columns([C::Id, C::Site])
        .filter(here(place).add(which).add(C::StandsAlone.eq(false)))
        .filter(C::Name.is_null())
        .filter(C::Site.is_not_null())
        .into_tuple()
        .all(txn.conn())
        .await?;
    let found = bare.into_iter().map(|(id, name)| {
        let found = Found {
            name,
            goes: true,
            carries: false,
        };
        (id, found)
    });
    Ok(found.collect())
}

/// Looks through every company of the project for the name, also at those they never worked at.
async fn carry(
    txn: &Txn,
    place: Place,
    names: &Spelled,
    found: &mut BTreeMap<Uuid, Found>,
) -> Result<(), DbErr> {
    if names.is_empty() {
        return Ok(());
    }
    let mut after = Uuid::nil();
    loop {
        let page: Vec<(Uuid, Option<String>, Option<String>)> = company::Entity::find()
            .select_only()
            .columns([C::Id, C::Name, C::Site])
            .filter(here(place).add(C::Id.gt(after)))
            .order_by_asc(C::Id)
            .limit(PAGE)
            .into_tuple()
            .all(txn.conn())
            .await?;
        let Some((last, ..)) = page.last() else {
            return Ok(());
        };
        after = *last;
        for (id, name, site) in page {
            let carries = names.in_company(name.as_deref(), site.as_deref());
            if carries == Carries::Nothing {
                continue;
            }
            let one = found.entry(id).or_insert_with(|| Found {
                name: name.or(site).unwrap_or_default(),
                goes: false,
                carries: true,
            });
            one.carries = true;
            one.goes |= carries == Carries::Whole;
        }
    }
}

/// Removes a company with where it comes from and the pairs it is in, when nobody belongs to it and nothing was written about it, and says whether
/// it did.
async fn forget(txn: &Txn, place: Place, id: Uuid) -> Result<bool, DbErr> {
    // What was written about it still names it by its own id.
    let stays = async |company: Uuid| {
        let is_kept = has_people(txn, place, company).await? || is_above(txn, place, id).await?;
        Ok::<bool, DbErr>(is_kept || is_known(txn, place, id).await?)
    };
    if stays(id).await? {
        return Ok(false);
    }
    // Whoever puts somebody there at this moment looks at the id of the company, and whoever writes about it takes its row.
    // Another id for a while keeps both out until the end, and waits for those who came before. People who came go along.
    let taken = SystemIds.next();
    if !renumber(txn, place, id, taken).await? {
        return Ok(true);
    }
    if stays(taken).await? {
        renumber(txn, place, taken, id).await?;
        return Ok(false);
    }
    source::Entity::delete_many()
        .filter(source::Column::WorkspaceId.eq(place.workspace))
        .filter(source::Column::Subject.eq(Subject::Company))
        .filter(source::Column::SubjectId.eq(id))
        .exec(txn.conn())
        .await?;
    let in_a_pair = Condition::any()
        .add(duplicate::Column::One.eq(id))
        .add(duplicate::Column::Other.eq(id));
    duplicate::Entity::delete_many()
        .filter(duplicate::Column::WorkspaceId.eq(place.workspace))
        .filter(duplicate::Column::Subject.eq(Subject::Company))
        .filter(in_a_pair)
        .exec(txn.conn())
        .await?;
    company::Entity::delete_many()
        .filter(here(place).add(C::Id.eq(taken)))
        .exec(txn.conn())
        .await?;
    Ok(true)
}

async fn renumber(txn: &Txn, place: Place, id: Uuid, to: Uuid) -> Result<bool, DbErr> {
    let changed = company::Entity::update_many()
        .col_expr(C::Id, Expr::value(to))
        .filter(here(place).add(C::Id.eq(id)))
        .exec(txn.conn())
        .await?;
    Ok(changed.rows_affected == 1)
}

/// Whether anybody works or worked there. While a workspace moves, somebody can be in the other one before their company. So
/// this asks for the id alone, which no other company of the server has. Where they worked moves with the company.
async fn has_people(txn: &Txn, place: Place, id: Uuid) -> Result<bool, DbErr> {
    let works = person::Entity::find()
        .filter(person::Column::CompanyId.eq(id))
        .exists(txn.conn());
    let worked = position::Entity::find()
        .filter(position::Column::WorkspaceId.eq(place.workspace))
        .filter(position::Column::CompanyId.eq(id))
        .exists(txn.conn());
    Ok(works.await? || worked.await?)
}

/// Whether another company belongs to it.
async fn is_above(txn: &Txn, place: Place, id: Uuid) -> Result<bool, DbErr> {
    let below = company::Entity::find().filter(here(place).add(C::BelongsTo.eq(id)));
    below.exists(txn.conn()).await
}

/// Whether somebody gave the company a tag or a note, wrote down to which other one it belongs, or anything is known about
/// it.
async fn is_known(txn: &Txn, place: Place, id: Uuid) -> Result<bool, DbErr> {
    let has_tag = tagged::Entity::find()
        .filter(tagged::Column::WorkspaceId.eq(place.workspace))
        .filter(tagged::Column::Subject.eq(Subject::Company))
        .filter(tagged::Column::SubjectId.eq(id))
        .exists(txn.conn());
    let has_note = note::Entity::find()
        .filter(note::Column::WorkspaceId.eq(place.workspace))
        .filter(note::Column::Subject.eq(Subject::Company))
        .filter(note::Column::SubjectId.eq(id))
        .exists(txn.conn());
    let has_fact = fact::Entity::find()
        .filter(fact::Column::WorkspaceId.eq(place.workspace))
        .filter(fact::Column::Subject.eq(Subject::Company))
        .filter(fact::Column::SubjectId.eq(id))
        .exists(txn.conn());
    let has_owner = company::Entity::find()
        .filter(here(place).add(C::Id.eq(id)))
        .filter(C::BelongsTo.is_not_null())
        .exists(txn.conn());
    Ok(has_tag.await? || has_note.await? || has_fact.await? || has_owner.await?)
}
