// SPDX-License-Identifier: Apache-2.0
//! Somebody is erased. Every way to erase somebody comes through here: in one project, everywhere, and when a workspace
//! moves to one that erased them before.

mod companies;
mod details;
mod introducers;
pub(crate) mod merged;
mod names;
mod notes;
mod reached;

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_people_api::{ContactId, Erased, MAX_STILL_NAMED};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::{QuerySelect as _, QueryTrait as _};

use self::names::{Names, Spelled};
use self::reached::Reached;
use crate::known::{self, NoMarks};
use crate::people::details::{FIRST_NAME, LAST_NAME};
use crate::tables::kinds::Subject;
use crate::tables::{
    self, about_any_of, duplicate, fact, merge, merges_of, note, of_one, pairs_of, person,
    position, relation, source, tagged,
};

/// A project of a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    workspace: Uuid,
    project: Uuid,
}

/// What says where somebody was in one project.
#[derive(Debug, Default)]
struct Trace {
    /// The companies they work and worked at.
    companies: BTreeSet<Uuid>,
    /// The sites behind every address they have and had.
    sites: BTreeSet<String>,
}

impl Trace {
    fn add(&mut self, row: &person::Model) {
        self.companies.extend(row.company_id);
        let had = row.first_address.as_deref();
        let had = had.and_then(|address| address.split_once('@'));
        let sites = [row.address_site.as_deref(), had.map(|(_, site)| site)];
        for site in sites.into_iter().flatten() {
            self.sites.insert(site.to_owned());
        }
    }
}

/// What somebody was called and how they were reached, as others may have typed it.
#[derive(Debug)]
struct Called {
    names: Spelled,
    reached: Reached,
}

impl Called {
    /// Whether a text says who they were and nothing else. A login that is only their first or last name is the one of
    /// others too, so it does not count here.
    fn is(&self, text: &str) -> bool {
        self.names.are(text) || (self.reached.is(text) && !self.names.is_one_of(text))
    }

    /// Whether a text says it among other words.
    fn is_in(&self, text: &str) -> bool {
        self.names.are_in(text) || self.reached.is_in(text)
    }

    fn is_empty(&self) -> bool {
        self.names.is_empty() && self.reached.is_empty()
    }
}

/// Forgets somebody in the tables of this module, in one project or in the whole workspace.
///
/// In one project the id stays, and they can be added again. In the whole workspace every id a merge or a new address gave
/// them goes, and only they themselves come back, with an id of their own.
///
/// No project knows all of their ids: here they are one with a second id, and there that one is one with a third. So each
/// id that goes is asked for the next ones. It is asked after its rows are taken, and whoever gives the person another id
/// takes the same rows, so none comes later.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the operation that erases somebody calls it, and the data plan only follows what others ordered"
    )
)]
pub(crate) async fn erase(
    txn: &Txn,
    workspace: WorkspaceId,
    contact: ContactId,
    project: Option<ProjectId>,
) -> Result<Erased, NoMarks> {
    if let Some(project) = project {
        let held = tables::hold(txn, workspace, project, contact.uuid()).await?;
        return Ok(forget_rows(txn, held.into_iter().collect()).await?);
    }
    let mut known = BTreeSet::from([contact.uuid()]);
    let mut gone = BTreeSet::new();
    while let Some(id) = known.pop_first() {
        let Some(apart) = known::part(txn, workspace, id).await? else {
            continue;
        };
        tables::give(txn, (workspace, id), (workspace, apart)).await?;
        gone.insert(apart);
        let rows = tables::everywhere(txn, workspace, apart).await?;
        let theirs = tables::ids_of(txn, apart, &rows).await?;
        known.extend(theirs.difference(&gone));
    }
    let mut rows = Vec::new();
    for id in gone {
        rows.extend(tables::everywhere(txn, workspace, id).await?);
    }
    Ok(forget_rows(txn, rows).await?)
}

/// Removes everything every project of a workspace knows about somebody, under each id they have there.
pub(crate) async fn forget(
    txn: &Txn,
    workspace: WorkspaceId,
    contact: Uuid,
) -> Result<Erased, DbErr> {
    let rows = tables::everywhere(txn, workspace, contact).await?;
    forget_rows(txn, rows).await
}

/// Removes everything about one person in the projects of these rows, under each id they have there, and the companies that
/// were here only because of them. Every project is asked for each name, address and login they have in any of these.
async fn forget_rows(txn: &Txn, rows: Vec<person::Model>) -> Result<Erased, DbErr> {
    let mut names = Names::default();
    let mut reached = Reached::default();
    let mut traces: BTreeMap<Place, Trace> = BTreeMap::new();
    for row in &rows {
        let place = Place {
            workspace: row.workspace_id,
            project: row.project_id,
        };
        let theirs = person::Entity::find().filter(of_one(row)).all(txn.conn());
        let trace = traces.entry(place).or_default();
        for one in theirs.await? {
            trace.add(&one);
            names.add(one.first_name.as_deref(), one.last_name.as_deref());
            reached.add_address(one.address.as_deref());
            reached.add_address(one.first_address.as_deref());
            reached.add_login(one.login.as_deref());
        }
        for (field, text) in had_names(txn, row).await? {
            match text {
                Some(text) if field == FIRST_NAME.as_str() => names.had(Some(&text), None),
                Some(text) => names.had(None, Some(&text)),
                None => {}
            }
        }
        for company in had_companies(txn, row).await? {
            trace.companies.insert(company);
        }
    }
    for row in &rows {
        forget_row(txn, row).await?;
    }
    let called = Called {
        names: names.spelled(),
        reached,
    };
    let mut erased = Erased {
        was_there: !rows.is_empty(),
        ..Erased::default()
    };
    for (place, trace) in traces {
        companies::let_go(txn, place, &trace, &called.names, &mut erased).await?;
        introducers::forget(txn, place, &called, &mut erased).await?;
        notes::look_for(txn, place, &called, &mut erased).await?;
        details::look_for(txn, place, &called, &mut erased).await?;
    }
    erased.gone.truncate(MAX_STILL_NAMED);
    erased.still_named.truncate(MAX_STILL_NAMED);
    Ok(erased)
}

/// So many more. The answer counts no further than its number goes.
fn count_on(number: &mut u32, more: usize) {
    *number = number.saturating_add(u32::try_from(more).unwrap_or(u32::MAX));
}

/// The companies they worked at before.
async fn had_companies(txn: &Txn, row: &person::Model) -> Result<Vec<Uuid>, DbErr> {
    let ids = person::Entity::find()
        .select_only()
        .column(person::Column::ContactId)
        .filter(of_one(row))
        .into_query();
    position::Entity::find()
        .select_only()
        .column(position::Column::CompanyId)
        .distinct()
        .filter(position::Column::WorkspaceId.eq(row.workspace_id))
        .filter(position::Column::ProjectId.eq(row.project_id))
        .filter(position::Column::ContactId.in_subquery(ids))
        .into_tuple()
        .all(txn.conn())
        .await
}

/// The first and last names they have and had, each with the field it stands in.
async fn had_names(txn: &Txn, row: &person::Model) -> Result<Vec<(String, Option<String>)>, DbErr> {
    let ids = person::Entity::find()
        .select_only()
        .column(person::Column::ContactId)
        .filter(of_one(row))
        .into_query();
    fact::Entity::find()
        .select_only()
        .column(fact::Column::Name)
        .column(fact::Column::Text)
        .filter(fact::Column::WorkspaceId.eq(row.workspace_id))
        .filter(fact::Column::ProjectId.eq(row.project_id))
        .filter(fact::Column::Subject.eq(Subject::Person))
        .filter(fact::Column::SubjectId.in_subquery(ids))
        .filter(fact::Column::Name.is_in([FIRST_NAME.as_str(), LAST_NAME.as_str()]))
        .into_tuple()
        .all(txn.conn())
        .await
}

async fn forget_row(txn: &Txn, row: &person::Model) -> Result<(), DbErr> {
    let ids = person::Entity::find()
        .select_only()
        .column(person::Column::ContactId)
        .filter(of_one(row))
        .into_query();
    source::Entity::delete_many()
        .filter(source::Column::WorkspaceId.eq(row.workspace_id))
        .filter(source::Column::ProjectId.eq(row.project_id))
        .filter(source::Column::Subject.eq(Subject::Person))
        .filter(source::Column::SubjectId.in_subquery(ids.clone()))
        .exec(txn.conn())
        .await?;
    tagged::Entity::delete_many()
        .filter(tagged::Column::WorkspaceId.eq(row.workspace_id))
        .filter(tagged::Column::ProjectId.eq(row.project_id))
        .filter(tagged::Column::Subject.eq(Subject::Person))
        .filter(tagged::Column::SubjectId.in_subquery(ids.clone()))
        .exec(txn.conn())
        .await?;
    note::Entity::delete_many()
        .filter(note::Column::WorkspaceId.eq(row.workspace_id))
        .filter(note::Column::ProjectId.eq(row.project_id))
        .filter(note::Column::Subject.eq(Subject::Person))
        .filter(note::Column::SubjectId.in_subquery(ids.clone()))
        .exec(txn.conn())
        .await?;
    fact::Entity::delete_many()
        .filter(fact::Column::WorkspaceId.eq(row.workspace_id))
        .filter(fact::Column::ProjectId.eq(row.project_id))
        .filter(fact::Column::Subject.eq(Subject::Person))
        .filter(fact::Column::SubjectId.in_subquery(ids.clone()))
        .exec(txn.conn())
        .await?;
    position::Entity::delete_many()
        .filter(position::Column::WorkspaceId.eq(row.workspace_id))
        .filter(position::Column::ProjectId.eq(row.project_id))
        .filter(position::Column::ContactId.in_subquery(ids.clone()))
        .exec(txn.conn())
        .await?;
    relation::Entity::delete_many()
        .filter(relation::Column::WorkspaceId.eq(row.workspace_id))
        .filter(relation::Column::ProjectId.eq(row.project_id))
        .filter(about_any_of(ids.clone()))
        .exec(txn.conn())
        .await?;
    duplicate::Entity::delete_many()
        .filter(duplicate::Column::WorkspaceId.eq(row.workspace_id))
        .filter(duplicate::Column::ProjectId.eq(row.project_id))
        .filter(pairs_of(Subject::Person, ids.clone()))
        .exec(txn.conn())
        .await?;
    merge::Entity::delete_many()
        .filter(merge::Column::WorkspaceId.eq(row.workspace_id))
        .filter(merge::Column::ProjectId.eq(row.project_id))
        .filter(merges_of(Subject::Person, ids))
        .exec(txn.conn())
        .await?;
    person::Entity::delete_many()
        .filter(of_one(row))
        .exec(txn.conn())
        .await
        .map(drop)
}
