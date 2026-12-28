// SPDX-License-Identifier: Apache-2.0
//! The brand of a project and its competitors, with their names and domains. A change of names, of domains or of the
//! way answers are read queues every stored answer of the project to be read again, the last 30 days first. Only new names
//! send a company back to the judge in an answer where it stands as it stood.

use std::collections::BTreeSet;

use ever_pinler_core::id::IdGenerator;
use ever_pinler_core::name::PartId;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::Condition;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, CaseStatement, Expr, ExprTrait as _, Func, OnConflict};
use sea_orm::{QueryOrder, QuerySelect};
use time::{Duration, OffsetDateTime};

use crate::domain::setup::{MOST_COMPETITORS, Name, TOO_MANY_COMPETITORS, Website};
use crate::store::days::{merge_counts, note_setting};
use crate::store::reading::{DOMAINS_MOVED, JUDGE_CHANGED, NAMES_CHANGED, NEW_ANSWER};
use crate::tables::answers::answer;
use crate::tables::judged::{claim, verdict};
use crate::tables::kinds::{CompanyKind, DomainKind, JudgeMode, SettingKind};
use crate::tables::setup::{brand, company, company_domain, company_name};
use crate::tables::work::rebuild;

/// Answers younger than this are read again first.
const RECENT: Duration = Duration::days(30);

/// What a new brand has in its old column for the months, which nothing reads: what an owner chose stands in
/// `visibility_retentions`.
const UNREAD_MONTHS: i32 = 13;

/// What a person saves of a company.
#[derive(Debug, Clone)]
pub(crate) struct CompanyWrite {
    pub(crate) names: Vec<Name>,
    pub(crate) description: Option<String>,
    pub(crate) domains: Vec<(String, DomainKind)>,
}

/// A model a person chose: its plugin, and the exact model when the plugin's own choice is not meant.
pub(crate) type ChosenModel = (PartId, Option<String>);

/// The model a person chose to read the answers of a project and to label its prompts. No draft of a set-up changes it.
pub(crate) fn chosen_judge(brand: &brand::Model) -> Option<ChosenModel> {
    let part = PartId::parse(brand.judge_plugin_id.as_deref()?).ok()?;
    Some((part, brand.judge_model.clone()))
}

/// The model the answers are read with; none when the brand is read for its names alone, or nobody chose a model.
pub(crate) fn reading_judge(brand: &brand::Model) -> Option<ChosenModel> {
    chosen_judge(brand).filter(|_| brand.judge_mode == JudgeMode::Model)
}

/// Whether a model reads each answer, which costs something each time. None does before a project has a brand.
pub(crate) fn a_model_reads(brand: Option<&brand::Model>) -> bool {
    brand.and_then(reading_judge).is_some()
}

/// What a person saves of a brand, beside its company.
#[derive(Debug, Clone)]
pub(crate) struct BrandWrite {
    pub(crate) website: Website,
    pub(crate) judge_mode: JudgeMode,
    /// The model that reads the answers; the one that stands when empty.
    pub(crate) judge: Option<ChosenModel>,
    pub(crate) company: CompanyWrite,
    /// The revision of the brand the person saw; nothing is saved over another one.
    pub(crate) seen: Option<i64>,
}

/// A company with its names, its own first, and its domains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompanyRead {
    pub(crate) company: company::Model,
    pub(crate) names: Vec<String>,
    pub(crate) domains: Vec<(String, DomainKind)>,
}

/// The name keys and the domains a company is found by in answers.
#[derive(Debug, Default, PartialEq, Eq)]
struct ReadingKeys {
    names: BTreeSet<String>,
    domains: BTreeSet<String>,
}

impl ReadingKeys {
    fn of(write: &CompanyWrite) -> Self {
        Self {
            names: write.names.iter().map(|one| one.key.clone()).collect(),
            domains: write.domains.iter().map(|one| one.0.clone()).collect(),
        }
    }
}

/// When the names of a company last changed, as far as it is known.
pub(crate) fn names_changed(company: &company::Model) -> OffsetDateTime {
    company.names_changed_at.unwrap_or(company.updated_at)
}

/// Why a save was refused, in a sentence for the person.
#[derive(Debug)]
pub(crate) enum Refused {
    Problem(Problem),
    Database(DbErr),
}

impl From<DbErr> for Refused {
    fn from(error: DbErr) -> Self {
        let taken = error
            .to_string()
            .contains("visibility_company_domains_once");
        if taken {
            let sentence = "This domain belongs to another company of the project.";
            return Self::Problem(Problem::new(409, "domain_taken", sentence));
        }
        Self::Database(error)
    }
}

/// What a save needs beside its rows.
pub(crate) struct Writer<'a> {
    pub(crate) txn: &'a TenantTxn,
    pub(crate) ids: &'a dyn IdGenerator,
    pub(crate) now: OffsetDateTime,
    pub(crate) project: Uuid,
}

impl Writer<'_> {
    fn workspace(&self) -> Uuid {
        self.txn.scope().workspace().uuid()
    }

    /// Saves the brand and its company. The site of the brand is always one of its domains.
    pub(crate) async fn save_brand(&self, write: BrandWrite) -> Result<brand::Model, Refused> {
        let conn = self.txn.conn();
        if let Some(seen) = write.seen {
            self.still_at(seen).await?;
        }
        let found = brand::Entity::find()
            .filter(brand::Column::ProjectId.eq(self.project))
            .one(conn)
            .await?;
        let mut row = match &found {
            Some(one) => brand::ActiveModel::from(one.clone()),
            None => brand::ActiveModel {
                id: Set(self.ids.next()),
                workspace_id: Set(self.workspace()),
                project_id: Set(self.project),
                judge_connection_id: Set(None),
                retention_months: Set(UNREAD_MONTHS),
                revision: Set(0),
                created_at: Set(self.now),
                ..Default::default()
            },
        };
        let mut company = write.company;
        let site = (write.website.host.clone(), DomainKind::Site);
        if !company.domains.contains(&site) {
            company.domains.insert(0, site);
        }
        let name = company.names.first().map(|name| name.name.clone());
        row.name.set_ne(name.unwrap_or_default());
        row.host.set_ne(write.website.host);
        row.scope_path.set_ne(write.website.path);
        row.description.set_ne(company.description.clone());
        row.judge_mode.set_ne(write.judge_mode);
        if let Some((plugin, model)) = write.judge {
            row.judge_plugin_id.set_ne(Some(plugin.to_string()));
            row.judge_model.set_ne(model);
            if row.judge_plugin_id.is_set() {
                // A connection belongs to one plugin.
                row.judge_connection_id = Set(None);
            }
        }
        let differs = row.is_changed();
        row.updated_at = Set(self.now);
        let own = company::Entity::find()
            .filter(company::Column::ProjectId.eq(self.project))
            .filter(company::Column::Kind.eq(CompanyKind::Brand))
            .one(conn)
            .await?;
        let changed = self
            .save_company(own.map(|one| one.id), CompanyKind::Brand, company)
            .await?;
        if changed.is_some() || differs {
            let revision = found.as_ref().map_or(0, |one| one.revision) + 1;
            row.revision = Set(revision);
        }
        let saved = if found.is_some() {
            row.update(conn).await?
        } else {
            row.insert(conn).await?
        };
        let judged = found.is_some_and(|one| reading_judge(&one) != reading_judge(&saved));
        let judged = judged.then_some(JUDGE_CHANGED);
        for reason in [changed, judged].into_iter().flatten() {
            self.queue_rebuilds(saved.revision, reason).await?;
        }
        Ok(saved)
    }

    /// Refuses a save that was written over an older state of the brand, so nothing another person saved meanwhile is
    /// lost. The statement writes, so a second save of the same state waits here until the first one is done. A project
    /// without a brand stands at 0.
    async fn still_at(&self, seen: i64) -> Result<(), Refused> {
        let held = brand::Entity::update_many()
            .col_expr(brand::Column::UpdatedAt, Expr::value(self.now))
            .filter(brand::Column::WorkspaceId.eq(self.workspace()))
            .filter(brand::Column::ProjectId.eq(self.project))
            .filter(brand::Column::Revision.eq(seen))
            .exec(self.txn.conn())
            .await?;
        let starts = seen == 0 && brand_row(self.txn, self.project).await?.is_none();
        if held.rows_affected > 0 || starts {
            return Ok(());
        }
        let sentence = "The brand was changed since you read it. Read it again, then save.";
        Err(Refused::Problem(Problem::conflict(
            "brand_changed",
            sentence,
        )))
    }

    /// Saves a competitor: a new one without an id, else the one with that id. Its id stays across renames.
    pub(crate) async fn save_competitor(
        &self,
        id: Option<Uuid>,
        write: CompanyWrite,
    ) -> Result<Uuid, Refused> {
        if id.is_none() {
            let competitors = company::Entity::find()
                .filter(company::Column::ProjectId.eq(self.project))
                .filter(company::Column::Kind.eq(CompanyKind::Competitor))
                .filter(company::Column::MergedInto.is_null())
                .count(self.txn.conn())
                .await?;
            if competitors >= MOST_COMPETITORS as u64 {
                return Err(Refused::Problem(Problem::new(
                    409,
                    "too_many_competitors",
                    TOO_MANY_COMPETITORS,
                )));
            }
        }
        let id = id.unwrap_or_else(|| self.ids.next());
        let exists = company::Entity::find_by_id(id).one(self.txn.conn()).await?;
        let theirs = exists.is_some_and(|one| {
            let merged = one.merged_into.is_some();
            merged || one.project_id != self.project || one.kind != CompanyKind::Competitor
        });
        if theirs {
            return Err(Refused::Problem(not_found()));
        }
        let changed = self
            .save_company(Some(id), CompanyKind::Competitor, write)
            .await?;
        if let Some(reason) = changed {
            let revision = self.brand_revision().await?;
            self.queue_rebuilds(revision, reason).await?;
        }
        Ok(id)
    }

    /// Removes a competitor with its names, domains, verdicts and day counts. The brand stays.
    pub(crate) async fn remove_competitor(&self, id: Uuid) -> Result<(), Refused> {
        let gone = company::Entity::delete_many()
            .filter(company::Column::Id.eq(id))
            .filter(company::Column::ProjectId.eq(self.project))
            .filter(company::Column::Kind.eq(CompanyKind::Competitor))
            .filter(company::Column::MergedInto.is_null())
            .exec(self.txn.conn())
            .await?;
        if gone.rows_affected == 0 {
            return Err(Refused::Problem(not_found()));
        }
        Ok(())
    }

    /// Merges competitors into a company of the project. Their names, domains, verdicts and claims go to it; where both
    /// have a verdict on one answer, the one of `into` stays until the answer is read again. The merged rows stay, marked,
    /// so links to them still lead somewhere.
    pub(crate) async fn merge(&self, into: Uuid, merged: &[Uuid]) -> Result<(), Refused> {
        let conn = self.txn.conn();
        let target = self.live_company(into).await?;
        let mut renamed = false;
        for &from in merged {
            let source = self.live_company(from).await?;
            if from == into || source.kind != CompanyKind::Competitor {
                let sentence = "Only competitors are merged, each into another company.";
                return Err(Refused::Problem(Problem::new(
                    422,
                    "invalid_merge",
                    sentence,
                )));
            }
            renamed |= self.move_names(from, into).await?;
            company_domain::Entity::update_many()
                .col_expr(company_domain::Column::CompanyId, Expr::value(into))
                .filter(company_domain::Column::CompanyId.eq(from))
                .exec(conn)
                .await?;
            self.move_verdicts(from, into).await?;
            claim::Entity::update_many()
                .col_expr(claim::Column::CompanyId, Expr::value(into))
                .filter(claim::Column::CompanyId.eq(from))
                .exec(conn)
                .await?;
            merge_counts(self.txn, self.project, from, into, self.now).await?;
            let revision = source.revision;
            let mut row = company::ActiveModel::from(source);
            row.merged_into = Set(Some(into));
            row.revision = Set(revision + 1);
            row.updated_at = Set(self.now);
            row.update(conn).await?;
        }
        if target.kind == CompanyKind::Brand {
            self.raise_brand().await?;
        }
        let revision = target.revision;
        let names_at = if renamed {
            self.now
        } else {
            names_changed(&target)
        };
        let mut row = company::ActiveModel::from(target);
        row.names_changed_at = Set(Some(names_at));
        row.revision = Set(revision + 1);
        row.updated_at = Set(self.now);
        row.update(conn).await?;
        let stamp = self.brand_revision().await?;
        self.queue_rebuilds(stamp, "merged").await?;
        Ok(())
    }

    /// A company of the project that was not merged into another.
    async fn live_company(&self, id: Uuid) -> Result<company::Model, Refused> {
        let found = company::Entity::find_by_id(id)
            .filter(company::Column::ProjectId.eq(self.project))
            .filter(company::Column::MergedInto.is_null())
            .one(self.txn.conn())
            .await?;
        found.ok_or_else(|| Refused::Problem(not_found()))
    }

    /// Gives the names of one company to another, and answers whether it got a new one; a key it has already is dropped.
    async fn move_names(&self, from: Uuid, into: Uuid) -> Result<bool, DbErr> {
        let conn = self.txn.conn();
        let kept = company_name::Entity::find()
            .filter(company_name::Column::CompanyId.eq(into))
            .all(conn)
            .await?;
        let keys: Vec<String> = kept.into_iter().map(|one| one.name_key).collect();
        company_name::Entity::delete_many()
            .filter(company_name::Column::CompanyId.eq(from))
            .filter(company_name::Column::NameKey.is_in(keys))
            .exec(conn)
            .await?;
        let moved = company_name::Entity::update_many()
            .col_expr(company_name::Column::CompanyId, Expr::value(into))
            .filter(company_name::Column::CompanyId.eq(from))
            .exec(conn)
            .await?;
        Ok(moved.rows_affected > 0)
    }

    /// Gives the verdicts of one company to another, on the answers the other has none for.
    async fn move_verdicts(&self, from: Uuid, into: Uuid) -> Result<(), DbErr> {
        let conn = self.txn.conn();
        let judged: Vec<Uuid> = verdict::Entity::find()
            .select_only()
            .column(verdict::Column::AnswerId)
            .filter(verdict::Column::CompanyId.eq(into))
            .into_tuple()
            .all(conn)
            .await?;
        for chunk in judged.chunks(1000) {
            verdict::Entity::delete_many()
                .filter(verdict::Column::CompanyId.eq(from))
                .filter(verdict::Column::AnswerId.is_in(chunk.iter().copied()))
                .exec(conn)
                .await?;
        }
        verdict::Entity::update_many()
            .col_expr(verdict::Column::CompanyId, Expr::value(into))
            .filter(verdict::Column::CompanyId.eq(from))
            .exec(conn)
            .await?;
        Ok(())
    }

    /// Writes a company with its names and domains. When that changes how answers are read, it answers why they are to be
    /// read again: other names, or other domains alone.
    async fn save_company(
        &self,
        id: Option<Uuid>,
        kind: CompanyKind,
        write: CompanyWrite,
    ) -> Result<Option<&'static str>, Refused> {
        let conn = self.txn.conn();
        let before = match id {
            Some(id) => company::Entity::find_by_id(id).one(conn).await?,
            None => None,
        };
        let name = write
            .names
            .first()
            .map_or_else(String::new, |one| one.name.clone());
        let keys = match &before {
            Some(one) => self.reading_keys(one.id).await?,
            None => ReadingKeys::default(),
        };
        let wanted = ReadingKeys::of(&write);
        let saved = if let Some(one) = before {
            let revision = one.revision;
            let names_at = if keys.names == wanted.names {
                names_changed(&one)
            } else {
                self.now
            };
            let mut row = company::ActiveModel::from(one);
            row.names_changed_at = Set(Some(names_at));
            row.name = Set(name);
            row.description = Set(write.description.clone());
            row.revision = Set(revision + 1);
            row.updated_at = Set(self.now);
            row.update(conn).await?
        } else {
            let row = company::ActiveModel {
                id: Set(id.unwrap_or_else(|| self.ids.next())),
                workspace_id: Set(self.workspace()),
                project_id: Set(self.project),
                kind: Set(kind),
                name: Set(name),
                description: Set(write.description.clone()),
                merged_into: Set(None),
                names_changed_at: Set(Some(self.now)),
                revision: Set(0),
                created_at: Set(self.now),
                updated_at: Set(self.now),
            };
            row.insert(conn).await?
        };
        company_name::Entity::delete_many()
            .filter(company_name::Column::CompanyId.eq(saved.id))
            .exec(conn)
            .await?;
        company_domain::Entity::delete_many()
            .filter(company_domain::Column::CompanyId.eq(saved.id))
            .exec(conn)
            .await?;
        for name in write.names {
            let row = company_name::ActiveModel {
                id: Set(self.ids.next()),
                workspace_id: Set(self.workspace()),
                project_id: Set(self.project),
                company_id: Set(saved.id),
                name: Set(name.name),
                name_key: Set(name.key),
                created_at: Set(self.now),
                updated_at: Set(self.now),
            };
            row.insert(conn).await?;
        }
        for (domain, kind) in write.domains {
            let row = company_domain::ActiveModel {
                id: Set(self.ids.next()),
                workspace_id: Set(self.workspace()),
                project_id: Set(self.project),
                company_id: Set(saved.id),
                domain: Set(domain),
                kind: Set(kind),
                created_at: Set(self.now),
                updated_at: Set(self.now),
            };
            row.insert(conn).await?;
        }
        Ok(if keys.names != wanted.names {
            Some(NAMES_CHANGED)
        } else if keys.domains != wanted.domains {
            Some(DOMAINS_MOVED)
        } else {
            None
        })
    }

    /// The name keys and the domains a company is found by in answers.
    async fn reading_keys(&self, company: Uuid) -> Result<ReadingKeys, DbErr> {
        let conn = self.txn.conn();
        let names = company_name::Entity::find()
            .filter(company_name::Column::CompanyId.eq(company))
            .all(conn)
            .await?;
        let domains = company_domain::Entity::find()
            .filter(company_domain::Column::CompanyId.eq(company))
            .all(conn)
            .await?;
        Ok(ReadingKeys {
            names: names.into_iter().map(|one| one.name_key).collect(),
            domains: domains.into_iter().map(|one| one.domain).collect(),
        })
    }

    /// Queues every stored answer to be read again after a cited domain went to a company or away from one: an answer
    /// that only writes a domain names its company. `own` says that the brand won or lost it. No model is asked.
    pub(crate) async fn domain_moved(&self, own: bool) -> Result<(), DbErr> {
        if own {
            self.raise_brand().await?;
        }
        let revision = self.brand_revision().await?;
        self.queue_rebuilds(revision, DOMAINS_MOVED).await
    }

    /// The names or domains of the brand changed without a save of the brand itself.
    async fn raise_brand(&self) -> Result<(), DbErr> {
        let next = Expr::col(brand::Column::Revision).add(1);
        brand::Entity::update_many()
            .col_expr(brand::Column::Revision, next)
            .col_expr(brand::Column::UpdatedAt, Expr::value(self.now))
            .filter(brand::Column::WorkspaceId.eq(self.workspace()))
            .filter(brand::Column::ProjectId.eq(self.project))
            .exec(self.txn.conn())
            .await?;
        Ok(())
    }

    async fn brand_revision(&self) -> Result<i64, DbErr> {
        let found = brand::Entity::find()
            .filter(brand::Column::ProjectId.eq(self.project))
            .one(self.txn.conn())
            .await?;
        Ok(found.map_or(0, |one| one.revision))
    }

    /// Queues every stored answer of the project once: the last 30 days first, then the older ones. A refused or empty
    /// answer is never read. One that waits already keeps the reason that asks for more: a new answer stays a new one,
    /// and a domain that moved changes no reason.
    pub(crate) async fn queue_rebuilds(&self, stamp: i64, reason: &str) -> Result<(), DbErr> {
        let conn = self.txn.conn();
        let answers: Vec<(Uuid, OffsetDateTime)> = answer::Entity::find()
            .select_only()
            .column(answer::Column::Id)
            .column(answer::Column::ReceivedAt)
            .filter(answer::Column::ProjectId.eq(self.project))
            .filter(
                Condition::any()
                    .add(answer::Column::Refused.is_null())
                    .add(answer::Column::Refused.eq(false)),
            )
            .filter(answer::Column::Text.ne(""))
            .order_by_desc(answer::Column::ReceivedAt)
            .into_tuple()
            .all(conn)
            .await?;
        let kept = Expr::col((rebuild::Entity, rebuild::Column::Priority));
        let asked = Expr::col((Alias::new("excluded"), rebuild::Column::Priority));
        let mut once = OnConflict::column(rebuild::Column::AnswerId)
            .value(rebuild::Column::Priority, Func::least([kept, asked]))
            .update_columns([rebuild::Column::Stamp, rebuild::Column::UpdatedAt])
            .to_owned();
        if reason != DOMAINS_MOVED {
            let waits = Expr::col((rebuild::Entity, rebuild::Column::Reason));
            let stays = CaseStatement::new()
                .case(waits.clone().eq(NEW_ANSWER), waits)
                .finally(reason);
            once.value(rebuild::Column::Reason, stays);
        }
        if !answers.is_empty() {
            let kind = match reason {
                DOMAINS_MOVED => SettingKind::Domains,
                JUDGE_CHANGED => SettingKind::Judge,
                _ => SettingKind::Names,
            };
            note_setting(self.txn, self.ids, self.project, kind, self.now).await?;
        }
        for chunk in answers.chunks(500) {
            let rows = chunk.iter().map(|(answer, received)| rebuild::ActiveModel {
                id: Set(self.ids.next()),
                workspace_id: Set(self.workspace()),
                project_id: Set(self.project),
                answer_id: Set(*answer),
                reason: Set(reason.to_owned()),
                priority: Set(if self.now - *received <= RECENT { 1 } else { 2 }),
                stamp: Set(stamp),
                created_at: Set(self.now),
                updated_at: Set(self.now),
            });
            rebuild::Entity::insert_many(rows)
                .on_conflict(once.clone())
                .exec_without_returning(conn)
                .await?;
        }
        Ok(())
    }
}

/// The brand row of a project, its company aside.
pub(crate) async fn brand_row(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Option<brand::Model>, DbErr> {
    brand::Entity::find()
        .filter(brand::Column::ProjectId.eq(project))
        .one(txn.conn())
        .await
}

/// The brand of a project, with its company.
pub(crate) async fn brand_of(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Option<(brand::Model, CompanyRead)>, DbErr> {
    let conn = txn.conn();
    let found = brand::Entity::find()
        .filter(brand::Column::ProjectId.eq(project))
        .one(conn)
        .await?;
    let Some(found) = found else {
        return Ok(None);
    };
    let companies = companies_of(txn, project, CompanyKind::Brand).await?;
    Ok(companies.into_iter().next().map(|company| (found, company)))
}

/// The companies of a kind of a project that were not merged, in the order they were made.
pub(crate) async fn companies_of(
    txn: &TenantTxn,
    project: Uuid,
    kind: CompanyKind,
) -> Result<Vec<CompanyRead>, DbErr> {
    let conn = txn.conn();
    let companies = company::Entity::find()
        .filter(company::Column::ProjectId.eq(project))
        .filter(company::Column::Kind.eq(kind))
        .filter(company::Column::MergedInto.is_null())
        .order_by_asc(company::Column::CreatedAt)
        .order_by_asc(company::Column::Id)
        .all(conn)
        .await?;
    let ids: Vec<Uuid> = companies.iter().map(|one| one.id).collect();
    let names = company_name::Entity::find()
        .filter(company_name::Column::CompanyId.is_in(ids.clone()))
        .order_by_asc(company_name::Column::CreatedAt)
        .order_by_asc(company_name::Column::Id)
        .all(conn)
        .await?;
    let domains = company_domain::Entity::find()
        .filter(company_domain::Column::CompanyId.is_in(ids))
        .order_by_asc(company_domain::Column::CreatedAt)
        .order_by_asc(company_domain::Column::Id)
        .all(conn)
        .await?;
    let read = companies.into_iter().map(|company| {
        let own = |id: Uuid| id == company.id;
        CompanyRead {
            names: names
                .iter()
                .filter(|one| own(one.company_id))
                .map(|one| one.name.clone())
                .collect(),
            domains: domains
                .iter()
                .filter(|one| own(one.company_id))
                .map(|one| (one.domain.clone(), one.kind))
                .collect(),
            company,
        }
    });
    Ok(read.collect())
}

fn not_found() -> Problem {
    Problem::new(
        404,
        "company_not_found",
        "This company is not tracked in this project.",
    )
}
