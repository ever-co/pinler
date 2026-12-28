// SPDX-License-Identifier: Apache-2.0
//! Somebody who was erased can still stand on the page of others as the one who introduced them, typed as a name, an address
//! or a login.

use ever_pinler_db::{DbErr, Txn};
use ever_pinler_people_api::{ContactId, Erased, MAX_STILL_NAMED, StillIntroduced};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _};

use super::{Called, Place, count_on};
use crate::tables::kinds::RelationKind;
use crate::tables::relation::{self, Column as C};

const PAGE: u64 = 1_000;

/// Takes the person away where somebody typed exactly what they are called or reached by as who introduced another person
/// of the project. It notes how many lines went, and whose page still says it among other words.
pub(super) async fn forget(
    txn: &Txn,
    place: Place,
    called: &Called,
    erased: &mut Erased,
) -> Result<(), DbErr> {
    if called.is_empty() {
        return Ok(());
    }
    let mut after = Uuid::nil();
    loop {
        let page: Vec<(Uuid, Uuid, String)> = relation::Entity::find()
            .select_only()
            .columns([C::Id, C::ContactId, C::Name])
            .filter(C::WorkspaceId.eq(place.workspace))
            .filter(C::ProjectId.eq(place.project))
            .filter(C::Kind.eq(RelationKind::IntroducedBy))
            .filter(C::Name.is_not_null())
            .filter(C::Id.gt(after))
            .order_by_asc(C::Id)
            .limit(PAGE)
            .into_tuple()
            .all(txn.conn())
            .await?;
        let Some((last, ..)) = page.last() else {
            return Ok(());
        };
        after = *last;
        let mut gone = Vec::new();
        for (id, contact, name) in page {
            if called.is(&name) {
                gone.push(id);
            } else if called.is_in(&name) && erased.still_introduced.len() < MAX_STILL_NAMED {
                erased.still_introduced.push(StillIntroduced {
                    project: ProjectId(place.project),
                    contact: ContactId(contact),
                });
            }
        }
        if gone.is_empty() {
            continue;
        }
        count_on(&mut erased.introduced, gone.len());
        relation::Entity::delete_many()
            .filter(C::WorkspaceId.eq(place.workspace))
            .filter(C::Id.is_in(gone))
            .exec(txn.conn())
            .await?;
    }
}
