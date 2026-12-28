// SPDX-License-Identifier: Apache-2.0
//! Two people who were made one are two again.
//!
//! What the merge gave to the one who stayed goes, and what it took the place of comes back. Whatever somebody changed
//! since then stays as it is. Merges of the same person are taken back in turn, the last one first, so each finds what it
//! left.

use std::collections::BTreeSet;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{ContactId, ContactParted};
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, IntoActiveModel as _, QueryOrder as _, QuerySelect as _};
use time::{Duration, OffsetDateTime};

use super::pairs::Pair;
use crate::people::{Halt, People, details};
use crate::tables::duplicate::{self, PairState, Reasons};
use crate::tables::kinds::{FactState, Subject};
use crate::tables::merge::{self, Column as M, Gave};
use crate::tables::source::{self, By};
use crate::tables::{fact, person, tagged};

/// How long two can be made of one again.
pub(crate) const UNDO: Duration = Duration::days(30);

fn cannot_undo(sentence: &str) -> Halt {
    Problem::conflict("cannot_undo", sentence).into()
}

/// Forgets what somebody had before each merge of a workspace that cannot be taken back any more. That it happened stays.
pub(super) async fn forget_old(cx: &ModuleContext, txn: &TenantTxn) -> Result<(), DbErr> {
    merge::Entity::update_many()
        .col_expr(M::Gave, Expr::value(None::<Gave>))
        .filter(M::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(M::Gave.is_not_null())
        .filter(M::At.lt(cx.now() - UNDO))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// A merge with the two it was about, each as their own row says it now.
#[derive(Debug, Clone)]
pub(crate) struct Merged {
    pub(crate) row: merge::Model,
    pub(crate) stays: person::Model,
    pub(crate) goes: person::Model,
    /// Whether a later merge of the one who stayed has to be taken back before.
    waits: bool,
}

impl Merged {
    /// Until when it can be taken back, if it can.
    pub(crate) fn can_undo_until(&self, now: OffsetDateTime) -> Option<OffsetDateTime> {
        let until = self.row.at + UNDO;
        let is_there = self.row.gave.is_some() && !self.waits && now <= until;
        is_there.then_some(until)
    }
}

/// A place the merge wrote a fact into that nobody changed since, with the fact that stood there before.
struct Stood {
    name: String,
    before: Option<fact::Model>,
}

impl People<'_> {
    fn merges(&self) -> Condition {
        Condition::all()
            .add(M::WorkspaceId.eq(self.workspace()))
            .add(M::ProjectId.eq(self.project.uuid()))
            .add(M::Subject.eq(Subject::Person))
    }

    async fn merge_of(&self, id: Uuid) -> Result<merge::Model, Halt> {
        let found = merge::Entity::find().filter(self.merges().add(M::Id.eq(id)));
        let found = found.one(self.txn.conn()).await?;
        found.ok_or_else(|| Problem::not_found("Merge was not found.").into())
    }

    /// Makes two of one again. Asked twice, the second time changes nothing.
    pub(crate) async fn undo_merge(&self, id: Uuid, by: &Actor) -> Result<(), Halt> {
        let merge = self.merge_of(id).await?;
        // Whoever changes one of them takes the row of the one who stayed first.
        let stays = self.hold_all([merge.stays]).await?.pop();
        // Somebody else may have taken it back while this waited.
        let merge = self.merge_of(id).await?;
        if merge.undone_at.is_some() {
            return Ok(());
        }
        let Some(gave) = merge
            .gave
            .as_ref()
            .filter(|_| self.now() <= merge.at + UNDO)
        else {
            return Err(cannot_undo("This was more than 30 days ago."));
        };
        let stays = stays.filter(|row| row.removed_at.is_none());
        let stays = stays.ok_or_else(|| cannot_undo("The person who stayed is not there."))?;
        if self.behind_others(&[&merge]).await?.contains(&merge.id) {
            let sentence = "They were merged with somebody else since. Undo that merge first.";
            return Err(cannot_undo(sentence));
        }

        self.lead_back(merge.goes, merge.stays).await?;
        self.take_tags_back(merge.stays, gave).await?;
        self.see_as_before(&merge, gave).await?;
        let stood = self.take_facts_back(&merge, gave).await?;
        let goes = self.hold_all([merge.goes]).await?.pop();
        let goes = self.whole(&goes.ok_or(Halt::Overtaken)?).await?;
        let rows = std::iter::once(&goes.person).chain(&goes.also);
        let addresses = rows.flat_map(|row| [row.address.clone(), row.first_address.clone()]);
        let addresses: BTreeSet<String> = addresses.flatten().collect();
        let has_theirs = stays.address.as_ref();
        let has_theirs = has_theirs.is_some_and(|address| addresses.contains(address));
        if has_theirs {
            self.let_places_speak(merge.stays, &gave.address.from)
                .await?;
        }
        let mut whole = self.whole(&stays).await?;
        give_back(&mut whole.person, &goes.person, gave, &stood, has_theirs);
        if let Some(before) = &gave.workplace
            && !self.said_where_they_work_since(&merge).await?
        {
            let there = self.companies_by_id(before.company.into_iter().collect());
            let is_there = !there.await?.is_empty();
            work_as_before(&mut whole.person, &goes.person, before, is_there);
        }
        self.store(whole).await?;
        self.store(goes).await?;
        self.are_two(&merge, by).await?;
        merge::Entity::update_many()
            .col_expr(M::UndoneBy, Expr::value(By(by.clone())))
            .col_expr(M::UndoneAt, Expr::value(self.now()))
            .col_expr(M::Gave, Expr::value(None::<Gave>))
            .filter(self.merges().add(M::Id.eq(id)))
            .exec(self.txn.conn())
            .await?;
        let parted = ContactParted {
            contact_id: ContactId(merge.stays),
            project_id: self.project,
            parted_id: ContactId(merge.goes),
        };
        Ok(self.emit(&parted).await?)
    }

    /// Whether one of these was made one with somebody else before, and it can still be taken back.
    pub(super) async fn has_merge_to_undo(&self, ids: [ContactId; 2]) -> Result<bool, DbErr> {
        let with_them = self
            .merges()
            .add(M::Stays.is_in(ids.map(ContactId::uuid)))
            .add(M::UndoneAt.is_null())
            .add(M::Gave.is_not_null())
            .add(M::At.gte(self.now() - UNDO));
        let found = merge::Entity::find().filter(with_them);
        found.exists(self.txn.conn()).await
    }

    /// The merges of these whose one who stayed was merged once more since, with whomever and whoever stayed.
    async fn behind_others(&self, merges: &[&merge::Model]) -> Result<BTreeSet<Uuid>, DbErr> {
        let stayed: BTreeSet<Uuid> = merges.iter().map(|one| one.stays).collect();
        let with_them = Condition::any()
            .add(M::Stays.is_in(stayed.iter().copied()))
            .add(M::Goes.is_in(stayed));
        let others: Vec<(Uuid, Uuid, Uuid, OffsetDateTime)> = merge::Entity::find()
            .select_only()
            .columns([M::Id, M::Stays, M::Goes, M::At])
            .filter(self.merges().add(with_them).add(M::UndoneAt.is_null()))
            .into_tuple()
            .all(self.txn.conn())
            .await?;
        let has_later_one = |one: &&&merge::Model| {
            others.iter().any(|(id, stays, goes, at)| {
                *id != one.id && *at >= one.at && [*stays, *goes].contains(&one.stays)
            })
        };
        let behind = merges.iter().filter(has_later_one);
        Ok(behind.map(|one| one.id).collect())
    }

    /// The one who went is somebody of their own again, and whoever was one with them before leads to them.
    async fn lead_back(&self, goes: Uuid, stays: Uuid) -> Result<(), DbErr> {
        use person::Column as C;
        let led: Vec<(Uuid, Option<Uuid>)> = person::Entity::find()
            .select_only()
            .columns([C::ContactId, C::JoinedTo])
            .filter(self.persons().add(C::MergedInto.eq(stays)))
            .into_tuple()
            .all(self.txn.conn())
            .await?;
        let theirs = whoever_came_with(goes, &led);
        person::Entity::update_many()
            .col_expr(C::MergedInto, Expr::value(None::<Uuid>))
            .col_expr(C::JoinedTo, Expr::value(None::<Uuid>))
            .filter(self.persons().add(C::ContactId.eq(goes)))
            .exec(self.txn.conn())
            .await?;
        person::Entity::update_many()
            .col_expr(C::MergedInto, Expr::value(goes))
            .filter(self.persons().add(C::ContactId.is_in(theirs)))
            .exec(self.txn.conn())
            .await?;
        Ok(())
    }

    async fn take_tags_back(&self, stays: Uuid, gave: &Gave) -> Result<(), DbErr> {
        let given = self
            .tagged(Subject::Person)
            .add(tagged::Column::SubjectId.eq(stays))
            .add(tagged::Column::TagId.is_in(gave.tags.iter().copied()));
        tagged::Entity::delete_many()
            .filter(given)
            .exec(self.txn.conn())
            .await?;
        Ok(())
    }

    fn facts_of(&self, person: Uuid, ids: &[Uuid]) -> Condition {
        use fact::Column as C;
        Condition::all()
            .add(C::WorkspaceId.eq(self.workspace()))
            .add(C::ProjectId.eq(self.project.uuid()))
            .add(C::Subject.eq(Subject::Person))
            .add(C::SubjectId.eq(person))
            .add(C::Id.is_in(ids.iter().copied()))
    }

    /// A fact both had with the same value says again where and when the one who stayed had it from, unless somebody wrote
    /// it once more since.
    async fn see_as_before(&self, merge: &merge::Model, gave: &Gave) -> Result<(), DbErr> {
        use fact::Column as C;
        for before in &gave.again {
            let unchanged = self.facts_of(merge.stays, &[before.fact]);
            fact::Entity::update_many()
                .col_expr(C::Source, Expr::value(fact::SeenAt(before.source.clone())))
                .col_expr(C::SetBy, Expr::value(before.by.clone()))
                .col_expr(C::ObservedAt, Expr::value(before.observed_at))
                .col_expr(C::EndsAt, Expr::value(before.ends_at))
                .col_expr(C::WrittenAt, Expr::value(before.written_at))
                .filter(unchanged.add(C::WrittenAt.lte(merge.at)))
                .exec(self.txn.conn())
                .await?;
        }
        Ok(())
    }

    /// Takes away the facts the merge wrote, and puts back those whose place they took. Where somebody wrote or cleared
    /// something since then, it stays so.
    async fn take_facts_back(
        &self,
        merge: &merge::Model,
        gave: &Gave,
    ) -> Result<Vec<Stood>, DbErr> {
        use fact::Column as C;
        let stays = merge.stays;
        fact::Entity::delete_many()
            .filter(self.facts_of(stays, &gave.emptied))
            .exec(self.txn.conn())
            .await?;
        // What somebody cleared since stays, because it says that the field is to be empty. So does a value they wrote
        // once more: it is their word by now.
        let given = self
            .facts_of(stays, &gave.facts)
            .add(C::ClearedAt.is_null())
            .add(C::WrittenAt.lte(merge.at));
        let given = fact::Entity::delete_many()
            .filter(given)
            .exec_with_returning(self.txn.conn())
            .await?;
        let ended = fact::Entity::find().filter(self.facts_of(stays, &gave.ended));
        let ended = ended.all(self.txn.conn()).await?;
        let stood = given
            .into_iter()
            .filter(|row| row.state == FactState::Current);
        let stood = stood.map(|given| {
            let mut ended = ended.iter();
            let same = |row: &&fact::Model| (&row.name, row.about) == (&given.name, given.about);
            Stood {
                before: ended.find(same).cloned(),
                name: given.name,
            }
        });
        let stood: Vec<Stood> = stood.collect();
        let back = stood.iter().filter_map(|one| one.before.as_ref());
        let back: Vec<Uuid> = back.map(|row| row.id).collect();
        fact::Entity::update_many()
            .col_expr(fact::Column::State, Expr::value(FactState::Current))
            .filter(self.facts_of(stays, &back))
            .exec(self.txn.conn())
            .await?;
        Ok(stood)
    }

    /// Whether somebody said since the merge where the one who stayed works, or that nobody knows it. Then the company and
    /// the workplace stay together as they were said.
    async fn said_where_they_work_since(&self, merge: &merge::Model) -> Result<bool, DbErr> {
        use fact::Column as C;
        let since = Condition::any()
            .add(C::WrittenAt.gt(merge.at))
            .add(C::ClearedAt.gt(merge.at));
        let said = Condition::all()
            .add(C::WorkspaceId.eq(self.workspace()))
            .add(C::ProjectId.eq(self.project.uuid()))
            .add(C::Subject.eq(Subject::Person))
            .add(C::SubjectId.eq(merge.stays))
            .add(C::Name.eq(details::COMPANY.as_str()))
            .add(since);
        let said = fact::Entity::find().filter(said);
        said.exists(self.txn.conn()).await
    }

    /// The places that gave the address they had speak for it again, and no other one.
    async fn let_places_speak(&self, stays: Uuid, from: &[Uuid]) -> Result<(), DbErr> {
        use sea_orm::sea_query::ExprTrait as _;
        let own = || self.sources().add(source::Column::SubjectId.eq(stays));
        let from = || source::Column::Id.is_in(from.iter().copied());
        for (which, speaks) in [(from().not(), false), (from(), true)] {
            source::Entity::update_many()
                .col_expr(source::Column::GaveAddress, Expr::value(speaks))
                .filter(own().add(which))
                .exec(self.txn.conn())
                .await?;
        }
        Ok(())
    }

    /// Notes that these two are different, so that nobody proposes or merges them again.
    async fn are_two(&self, merge: &merge::Model, by: &Actor) -> Result<(), DbErr> {
        use duplicate::Column as D;
        let pair = Pair::of(merge.stays, merge.goes);
        let is_this = self
            .duplicates(Subject::Person)
            .add(D::One.eq(pair.one))
            .add(D::Other.eq(pair.other));
        let known = duplicate::Entity::update_many()
            .col_expr(D::State, Expr::value(PairState::Different))
            .col_expr(D::DecidedBy, Expr::value(By(by.clone())))
            .col_expr(D::DecidedAt, Expr::value(self.now()))
            .filter(is_this)
            .exec(self.txn.conn())
            .await?;
        if known.rows_affected > 0 {
            return Ok(());
        }
        let row = duplicate::Model {
            workspace_id: self.workspace(),
            id: self.cx.ids().next(),
            project_id: self.project.uuid(),
            subject: Subject::Person,
            one: pair.one,
            other: pair.other,
            reasons: Reasons(Vec::new()),
            sure: false,
            state: PairState::Different,
            found_at: self.now(),
            decided_by: Some(By(by.clone())),
            decided_at: Some(self.now()),
        };
        duplicate::Entity::insert(row.into_active_model().reset_all())
            .exec_without_returning(self.txn.conn())
            .await?;
        Ok(())
    }

    /// The merges of people in this project, the latest first, or the one with this id.
    pub(crate) async fn list_merges(
        &self,
        only: Option<Uuid>,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<Merged>, DbErr> {
        let rows = merge::Entity::find()
            .filter(self.merges().add_option(only.map(|id| M::Id.eq(id))))
            .order_by_desc(M::Id)
            .limit(limit)
            .offset(offset)
            .all(self.txn.conn())
            .await?;
        self.with_people(rows).await
    }

    pub(crate) async fn one_merge(&self, id: Uuid) -> Result<Merged, Halt> {
        let row = self.merge_of(id).await?;
        let merged = self.with_people(vec![row]).await?.pop();
        merged.ok_or(Halt::Overtaken)
    }

    /// Whoever was removed since is still in the list, by name, until they are forgotten.
    async fn with_people(&self, rows: Vec<merge::Model>) -> Result<Vec<Merged>, DbErr> {
        let ids = rows.iter().flat_map(|row| [row.stays, row.goes]);
        let people = person::Entity::find()
            .filter(self.persons().add(person::Column::ContactId.is_in(ids)))
            .all(self.txn.conn())
            .await?;
        let behind = self.behind_others(&rows.iter().collect::<Vec<_>>()).await?;
        let of = |id: Uuid| people.iter().find(|row| row.contact_id == id).cloned();
        let merged = rows.into_iter().filter_map(|row| {
            let (stays, goes) = (of(row.stays)?, of(row.goes)?);
            let waits = row.undone_at.is_none() && behind.contains(&row.id);
            Some(Merged {
                row,
                stays,
                goes,
                waits,
            })
        });
        Ok(merged.collect())
    }
}

/// Of these ids, each with the one it was given to first, those that came along with this one.
fn whoever_came_with(goes: Uuid, led: &[(Uuid, Option<Uuid>)]) -> BTreeSet<Uuid> {
    let mut theirs = BTreeSet::from([goes]);
    loop {
        let came = led
            .iter()
            .filter(|(_, to)| to.is_some_and(|to| theirs.contains(&to)));
        let came: BTreeSet<Uuid> = came.map(|(one, _)| *one).collect();
        if came.is_subset(&theirs) {
            theirs.remove(&goes);
            return theirs;
        }
        theirs.extend(came);
    }
}

/// Gives the row of the one who stayed back what it said before, where it still says what the merge wrote.
fn give_back(
    stays: &mut person::Model,
    goes: &person::Model,
    gave: &Gave,
    stood: &[Stood],
    has_theirs: bool,
) {
    let mut profile = details::of(stays);
    for one in stood {
        let value = one.before.as_ref().and_then(fact::Model::value);
        details::copy_named(&mut profile, &one.name, value.as_ref());
    }
    if profile.note == goes.note {
        profile.note.clone_from(&gave.note);
    }
    details::write(stays, profile);
    if has_theirs {
        let before = &gave.address;
        stays.address.clone_from(&before.address);
        let site = before
            .address
            .as_deref()
            .and_then(|text| text.split_once('@'));
        stays.address_site = site.map(|(_, site)| site.to_owned());
        stays.address_state = before.state();
        stays.address_checked_at = before.checked_at;
        stays.told_by = before.told_by;
    }
    if stays.last_heard_at == gave.last_heard_at.max(goes.last_heard_at) {
        stays.last_heard_at = gave.last_heard_at;
    }
    if stays.last_written_at == gave.last_written_at.max(goes.last_written_at) {
        stays.last_written_at = gave.last_written_at;
    }
    stays.created_at = gave.created_at;
    stays.example = gave.example;
}

/// They work where they worked before, unless somebody changed it since or that company is gone.
fn work_as_before(
    stays: &mut person::Model,
    goes: &person::Model,
    before: &merge::WorkplaceBefore,
    is_there: bool,
) {
    if (stays.company_id, stays.company_since) == (goes.company_id, goes.company_since) {
        stays.company_id = before.company.filter(|_| is_there);
        stays.company_since = before.since.filter(|_| is_there);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_came_with_somebody_goes_with_them_again() {
        let id = Uuid::from_u128;
        // 2 was given to 1, 3 to 2 and 4 to 3 before. 5 and 6 belong to the one who stayed.
        let led = [
            (id(2), Some(id(1))),
            (id(4), Some(id(3))),
            (id(3), Some(id(2))),
            (id(5), Some(id(1))),
            (id(6), None),
        ];
        assert_eq!(whoever_came_with(id(2), &led), [id(3), id(4)].into());
        assert_eq!(whoever_came_with(id(5), &led), BTreeSet::new());
    }
}
