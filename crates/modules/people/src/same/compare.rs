// SPDX-License-Identifier: Apache-2.0
//! The nightly compare of one project.
//!
//! It reads in one transaction and writes in small ones, so nobody who changes a person waits for it. What changes in
//! between is asked again before a pair is written.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::DbErr;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, IntoActiveModel as _, QueryOrder as _, QuerySelect as _};

use super::nightly::note;
use super::pairs::{CompanyRow, Compared, Pair, PersonRow, Why};
use crate::people::People;
use crate::tables::duplicate::{self, Column as D, PairState, Reasons};
use crate::tables::kinds::Subject;
use crate::tables::{company, compare, person};

/// How many rows are read at once.
const PAGE: u64 = 5_000;

/// How many pairs are changed or taken back at once.
const WRITTEN_AT_ONCE: usize = 500;

/// How many pairs come at once. Their people are held meanwhile, so whoever changes one of them does not wait for long.
const NEW_AT_ONCE: usize = 20;

/// What to do so that the table holds these pairs.
#[derive(Debug, Default)]
struct Changes {
    /// Open pairs that are none any more.
    go: Vec<Uuid>,
    /// Open pairs for which other reasons count.
    change: Vec<(Uuid, Why)>,
    come: Vec<(Pair, Why)>,
}

impl Changes {
    fn between(known: &[duplicate::Model], mut wanted: BTreeMap<Pair, Why>) -> Self {
        let mut changes = Self::default();
        for row in known {
            let why = wanted.remove(&Pair::of(row.one, row.other));
            if row.state == PairState::Different {
                continue;
            }
            match why {
                None => changes.go.push(row.id),
                Some(why) if why.reasons.iter().eq(&row.reasons.0) && why.sure == row.sure => {}
                Some(why) => changes.change.push((row.id, why)),
            }
        }
        changes.come = wanted.into_iter().collect();
        changes
    }
}

impl People<'_> {
    pub(super) fn duplicates(&self, subject: Subject) -> Condition {
        Condition::all()
            .add(D::WorkspaceId.eq(self.workspace()))
            .add(D::ProjectId.eq(self.project.uuid()))
            .add(D::Subject.eq(subject))
    }

    /// Everybody of the project, a page at a time. Made-up people and whoever was removed are left out.
    async fn read_people(&self) -> Result<Compared, DbErr> {
        use person::Column as P;
        let mut read = Compared::default();
        let mut after = Uuid::nil();
        loop {
            let there = self
                .persons()
                .add(P::RemovedAt.is_null())
                .add(P::Example.eq(false))
                .add(P::ContactId.gt(after));
            let page: Vec<PersonRow> = person::Entity::find()
                .select_only()
                .columns([
                    P::ContactId,
                    P::MergedInto,
                    P::CreatedAt,
                    P::Address,
                    P::Host,
                    P::Login,
                    P::Link,
                    P::NameForm,
                    P::LastName,
                    P::Phone,
                    P::Company,
                    P::CompanyId,
                ])
                .filter(there)
                .order_by_asc(P::ContactId)
                .limit(PAGE)
                .into_model()
                .all(self.txn.conn())
                .await?;
            let Some(last) = page.last() else {
                return Ok(read);
            };
            after = last.contact_id;
            for row in page {
                read.person(row);
            }
        }
    }

    async fn read_all_companies(&self) -> Result<Compared, DbErr> {
        use company::Column as C;
        let mut read = Compared::default();
        let mut after = Uuid::nil();
        loop {
            let there = self.companies().add(C::Example.eq(false));
            let page: Vec<CompanyRow> = company::Entity::find()
                .select_only()
                .columns([C::Id, C::CreatedAt, C::Form, C::BelongsTo])
                .filter(there.add(C::Id.gt(after)))
                .order_by_asc(C::Id)
                .limit(PAGE)
                .into_model()
                .all(self.txn.conn())
                .await?;
            let Some(last) = page.last() else {
                return Ok(read);
            };
            after = last.id;
            for row in page {
                read.company(row);
            }
        }
    }

    async fn changes(&self, subject: Subject) -> Result<Changes, DbErr> {
        let known = duplicate::Entity::find()
            .filter(self.duplicates(subject))
            .all(self.txn.conn())
            .await?;
        let different = known.iter().filter(|row| row.state == PairState::Different);
        let different = different.map(|row| Pair::of(row.one, row.other)).collect();
        let read = match subject {
            Subject::Person => self.read_people().await?,
            Subject::Company => self.read_all_companies().await?,
        };
        Ok(Changes::between(&known, read.pairs(&different)))
    }

    /// Those of these ids that are still somebody of the project. They stay so until the end of the transaction.
    async fn still_here(
        &self,
        subject: Subject,
        ids: BTreeSet<Uuid>,
    ) -> Result<BTreeSet<Uuid>, DbErr> {
        let mut here = BTreeSet::new();
        // One after the other in the order of their ids, so that two who hold some of them wait for each other.
        for id in ids {
            let is_here = if subject == Subject::Person {
                let held = self.hold_all([id]).await?.pop();
                held.is_some_and(|row| row.merged_into.is_none() && row.removed_at.is_none())
            } else {
                self.held_company(id).await?.is_some()
            };
            if is_here {
                here.insert(id);
            }
        }
        Ok(here)
    }

    async fn propose(&self, subject: Subject, pairs: &[(Pair, Why)]) -> Result<(), DbErr> {
        let ids = pairs.iter().flat_map(|(pair, _)| [pair.one, pair.other]);
        let here = self.still_here(subject, ids.collect()).await?;
        let there = pairs
            .iter()
            .filter(|(pair, _)| here.contains(&pair.one) && here.contains(&pair.other));
        let rows = there.map(|(pair, why)| duplicate::Model {
            workspace_id: self.workspace(),
            id: self.cx.ids().next(),
            project_id: self.project.uuid(),
            subject,
            one: pair.one,
            other: pair.other,
            reasons: Reasons(why.reasons.iter().copied().collect()),
            sure: why.sure,
            state: PairState::Open,
            found_at: self.now(),
            decided_by: None,
            decided_at: None,
        });
        let rows = rows.map(|row| row.into_active_model().reset_all());
        let rows: Vec<duplicate::ActiveModel> = rows.collect();
        if rows.is_empty() {
            return Ok(());
        }
        duplicate::Entity::insert_many(rows)
            .on_conflict_do_nothing()
            .exec_without_returning(self.txn.conn())
            .await?;
        Ok(())
    }

    /// Takes these pairs back, unless somebody decided about them by now.
    async fn take_back(&self, subject: Subject, pairs: &[Uuid]) -> Result<(), DbErr> {
        let open = self.duplicates(subject).add(D::State.eq(PairState::Open));
        duplicate::Entity::delete_many()
            .filter(open.add(D::Id.is_in(pairs.iter().copied())))
            .exec(self.txn.conn())
            .await?;
        Ok(())
    }

    async fn say_why(&self, subject: Subject, pairs: &[(Uuid, Why)]) -> Result<(), DbErr> {
        for (id, why) in pairs {
            let reasons = Reasons(why.reasons.iter().copied().collect());
            duplicate::Entity::update_many()
                .col_expr(D::Reasons, Expr::value(reasons))
                .col_expr(D::Sure, Expr::value(why.sure))
                .filter(self.duplicates(subject).add(D::Id.eq(*id)))
                .exec(self.txn.conn())
                .await?;
        }
        Ok(())
    }
}

/// One small step of writing down what a compare found.
#[derive(Debug, Clone, Copy)]
enum Write<'a> {
    TakeBack(&'a [Uuid]),
    SayWhy(&'a [(Uuid, Why)]),
    Propose(&'a [(Pair, Why)]),
}

/// Compares the people and the companies of a project, each with the others, and keeps the pairs that look like one.
pub(crate) async fn compare(
    cx: &ModuleContext,
    scope: &TenantScope,
    project: ProjectId,
) -> Result<(), DbErr> {
    let txn = cx.txn(scope).await?;
    let people = People {
        cx,
        txn: &txn,
        project,
    };
    // Counted before it reads. Whoever is erased meanwhile makes the next night count again.
    let begun = compare::Model {
        workspace_id: people.workspace(),
        project_id: project.uuid(),
        compared_at: people.now(),
        counted: people.how_many().await?,
    };
    txn.commit().await?;
    for subject in [Subject::Person, Subject::Company] {
        let txn = cx.txn(scope).await?;
        let people = People {
            cx,
            txn: &txn,
            project,
        };
        let changes = people.changes(subject).await?;
        txn.commit().await?;
        let go = changes.go.chunks(WRITTEN_AT_ONCE).map(Write::TakeBack);
        let change = changes.change.chunks(WRITTEN_AT_ONCE).map(Write::SayWhy);
        let come = changes.come.chunks(NEW_AT_ONCE).map(Write::Propose);
        for write in go.chain(change).chain(come) {
            let txn = cx.txn(scope).await?;
            let people = People {
                cx,
                txn: &txn,
                project,
            };
            match write {
                Write::TakeBack(pairs) => people.take_back(subject, pairs).await?,
                Write::SayWhy(pairs) => people.say_why(subject, pairs).await?,
                Write::Propose(pairs) => people.propose(subject, pairs).await?,
            }
            txn.commit().await?;
        }
    }
    note(cx, scope, begun).await
}
