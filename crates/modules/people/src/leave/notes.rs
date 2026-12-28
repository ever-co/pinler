// SPDX-License-Identifier: Apache-2.0
//! The notes about others in which the name, an address or a login of somebody who was erased still stands. No machine
//! changes what somebody wrote: whoever erases is told where to look.

use ever_pinler_db::{DbErr, Txn};
use ever_pinler_people_api::{About, CompanyId, ContactId, Erased, MAX_STILL_NAMED, NotedAbout};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _};

use super::{Called, Place, count_on};
use crate::tables::kinds::Subject;
use crate::tables::note;

const PAGE: u64 = 1_000;

/// Counts the notes of a project that hold one of these names, addresses or logins, and gives the first of them.
pub(super) async fn look_for(
    txn: &Txn,
    place: Place,
    called: &Called,
    erased: &mut Erased,
) -> Result<(), DbErr> {
    use note::Column as C;
    if called.is_empty() {
        return Ok(());
    }
    let mut after = Uuid::nil();
    loop {
        let page: Vec<(Uuid, Subject, Uuid, String)> = note::Entity::find()
            .select_only()
            .columns([C::Id, C::Subject, C::SubjectId, C::Text])
            .filter(C::WorkspaceId.eq(place.workspace))
            .filter(C::ProjectId.eq(place.project))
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
        for (note, subject, about, text) in page {
            if !called.is_in(&text) {
                continue;
            }
            count_on(&mut erased.notes.number, 1);
            if erased.notes.first.len() < MAX_STILL_NAMED {
                erased.notes.first.push(NotedAbout {
                    project: ProjectId(place.project),
                    note,
                    about: match subject {
                        Subject::Person => About::Contact(ContactId(about)),
                        Subject::Company => About::Company(CompanyId(about)),
                    },
                });
            }
        }
    }
}
