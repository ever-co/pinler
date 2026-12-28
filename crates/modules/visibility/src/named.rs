// SPDX-License-Identifier: Apache-2.0
//! `visibility.named@1`: who the stored answers name, counted by the database over the spans a caller cuts.
//!
//! The day tables hold days in UTC, so a caller with days of another time zone is answered from the answers themselves.

use std::collections::HashMap;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::span::Span;
use ever_pinler_db::{DbErr, TenantTxn, unanswered};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_visibility_api::{
    AnswersNaming, NamedCompanies, NamedCompaniesAsked, NamedCompany, NamedInAnswers,
    NamedSpansAsked, ProjectNamed,
};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, Asterisk, Expr, ExprTrait, Func, Query, SelectStatement};
use sea_orm::{QueryOrder, QuerySelect};

use crate::store::companies::brand_row;
use crate::tables::answers::{answer, slot};
use crate::tables::judged::verdict;
use crate::tables::kinds::{CompanyKind, DomainKind, MentionState};
use crate::tables::setup::{company, company_domain};

/// The states of a company an answer names.
pub(crate) const NAMING: [MentionState; 2] = [MentionState::Named, MentionState::Unjudged];

/// The names of what a query makes: the place of a span, how many answers, and how many of them name a company.
const SPAN: &str = "span";
const ANSWERS: &str = "answers";
const NAMED: &str = "naming";

/// The service, over the tables of the workspace a call is for.
pub(crate) struct NamedService(pub(crate) ModuleContext);

#[async_trait]
impl NamedInAnswers for NamedService {
    async fn named_spans(&self, call: &Call, asked: NamedSpansAsked) -> Answer<Vec<ProjectNamed>> {
        let whole = asked.check()?;
        let txn = self.0.txn(&call.scope()?).await.map_err(unanswered)?;
        let projects: Vec<Uuid> = asked.projects.iter().map(|project| project.0).collect();
        let rows = naming_brand(&txn, &projects, &asked.spans, whole).await;
        let rows = rows.map_err(unanswered)?;
        txn.commit().await.map_err(unanswered)?;
        let mut found: HashMap<Uuid, Vec<Option<AnswersNaming>>> = HashMap::new();
        for (project, span, answers, named) in rows {
            let spans = found
                .entry(project)
                .or_insert_with(|| vec![None; asked.spans.len()]);
            let place = usize::try_from(span - 1).ok();
            if let Some(kept) = place.and_then(|place| spans.get_mut(place)) {
                *kept = Some(AnswersNaming {
                    answers: count(answers),
                    named: count(named),
                });
            }
        }
        let named = asked.projects.into_iter().filter_map(|project| {
            let spans = found.remove(&project.0)?;
            Some(ProjectNamed { project, spans })
        });
        Ok(named.collect())
    }

    async fn named_companies(
        &self,
        call: &Call,
        asked: NamedCompaniesAsked,
    ) -> Answer<NamedCompanies> {
        let txn = self.0.txn(&call.scope()?).await.map_err(unanswered)?;
        let named = companies(&txn, asked.project.0, asked.span).await;
        let named = named.map_err(unanswered)?;
        txn.commit().await.map_err(unanswered)?;
        Ok(named)
    }
}

fn count(number: i64) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

/// When an answer counts: when its sample was due, or when an imported one was asked.
fn moment() -> Expr {
    let due = Expr::col((slot::Entity, slot::Column::DueAt));
    let asked = Expr::col((answer::Entity, answer::Column::AskedAt));
    Expr::expr(Func::coalesce([due, asked]))
}

/// The answers of these projects that count in a span. An answer comes after its moment, so the index on when it came
/// leaves out the older ones.
fn counting(projects: &[Uuid], whole: Span) -> SelectStatement {
    use answer::Column as A;
    let of_slot = Expr::col((slot::Entity, slot::Column::Id)).equals((answer::Entity, A::SlotId));
    let column = |column: A| Expr::col((answer::Entity, column));
    Query::select()
        .from(answer::Entity)
        .left_join(slot::Entity, of_slot)
        .and_where(column(A::ProjectId).is_in(projects.iter().copied()))
        .and_where(column(A::ReceivedAt).gte(whole.from))
        .and_where(moment().gte(whole.from))
        .and_where(moment().lt(whole.until))
        .and_where(column(A::DerivedVersion).gt(0))
        .and_where(column(A::Text).ne(""))
        .to_owned()
}

/// A project, the place of a span from 1, its answers, and those that name the brand.
type Naming = (Uuid, i32, i64, i64);

async fn naming_brand(
    txn: &TenantTxn,
    projects: &[Uuid],
    spans: &[Span],
    whole: Span,
) -> Result<Vec<Naming>, DbErr> {
    let starts: Vec<_> = spans.iter().map(|span| span.from).collect();
    let place = Func::cust(Alias::new("width_bucket")).arg(moment());
    let of_project = (answer::Entity, answer::Column::ProjectId);
    let is_brand = Expr::col((company::Entity, company::Column::ProjectId))
        .equals(of_project)
        .and(Expr::col((company::Entity, company::Column::Kind)).eq(CompanyKind::Brand));
    let names_it = Expr::col((verdict::Entity, verdict::Column::AnswerId))
        .equals((answer::Entity, answer::Column::Id))
        .and(
            Expr::col((verdict::Entity, verdict::Column::CompanyId))
                .equals((company::Entity, company::Column::Id)),
        )
        .and(Expr::col((verdict::Entity, verdict::Column::State)).is_in(NAMING));
    let verdict_id = Expr::col((verdict::Entity, verdict::Column::Id));
    let mut query = counting(projects, whole);
    query
        .column(of_project)
        .expr_as(place.arg(starts), Alias::new(SPAN))
        .expr_as(Expr::col(Asterisk).count(), Alias::new(ANSWERS))
        .expr_as(verdict_id.count(), Alias::new(NAMED))
        .inner_join(company::Entity, is_brand)
        .left_join(verdict::Entity, names_it)
        .group_by_col(of_project)
        .group_by_col(Alias::new(SPAN));
    let rows = txn.conn().query_all(&query).await?;
    rows.iter()
        .map(sea_orm::QueryResult::try_get_many_by_index)
        .collect()
}

async fn companies(txn: &TenantTxn, project: Uuid, span: Span) -> Result<NamedCompanies, DbErr> {
    let mut all = counting(&[project], span);
    all.expr_as(Expr::col(Asterisk).count(), Alias::new(ANSWERS));
    let answers = match txn.conn().query_one(&all).await? {
        Some(row) => row.try_get_by_index::<i64>(0)?,
        None => 0,
    };
    let mut these = counting(&[project], span);
    these.column((answer::Entity, answer::Column::Id));
    let named: Vec<(Uuid, i64)> = verdict::Entity::find()
        .select_only()
        .column(verdict::Column::CompanyId)
        .column_as(Expr::col(Asterisk).count(), NAMED)
        .filter(verdict::Column::ProjectId.eq(project))
        .filter(verdict::Column::State.is_in(NAMING))
        .filter(verdict::Column::AnswerId.in_subquery(these))
        .group_by(verdict::Column::CompanyId)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let named: HashMap<Uuid, i64> = named.into_iter().collect();
    let mut hosts = hosts_of(txn, project, named.keys().copied()).await?;
    let followed = company::Entity::find()
        .filter(company::Column::Id.is_in(named.keys().copied()))
        .all(txn.conn())
        .await?;
    let brand = brand_row(txn, project).await?;
    let mut companies: Vec<NamedCompany> = followed
        .into_iter()
        .map(|one| {
            let own = one.kind == CompanyKind::Brand;
            let site = brand.as_ref().filter(|_| own).map(|one| one.host.clone());
            NamedCompany {
                host: site.or_else(|| hosts.remove(&one.id)),
                answers: count(named.get(&one.id).copied().unwrap_or_default()),
                name: one.name,
                own,
            }
        })
        .collect();
    companies.sort_by(|one, other| {
        let place = |company: &NamedCompany| (std::cmp::Reverse(company.answers), !company.own);
        (place(one), &one.name).cmp(&(place(other), &other.name))
    });
    Ok(NamedCompanies {
        answers: count(answers),
        companies,
    })
}

/// The first site of each of these companies.
async fn hosts_of(
    txn: &TenantTxn,
    project: Uuid,
    companies: impl Iterator<Item = Uuid>,
) -> Result<HashMap<Uuid, String>, DbErr> {
    let rows = company_domain::Entity::find()
        .filter(company_domain::Column::ProjectId.eq(project))
        .filter(company_domain::Column::CompanyId.is_in(companies))
        .filter(company_domain::Column::Kind.eq(DomainKind::Site))
        .order_by_asc(company_domain::Column::CreatedAt)
        .order_by_asc(company_domain::Column::Id)
        .all(txn.conn())
        .await?;
    let mut hosts = HashMap::new();
    for row in rows {
        hosts.entry(row.company_id).or_insert(row.domain);
    }
    Ok(hosts)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ever_pinler_core::id::{IdGenerator as _, SystemIds};
    use ever_pinler_core::principal::Workspace;
    use ever_pinler_core::scope::TenantScope;
    use ever_pinler_db::testing::TestDatabase;
    use ever_pinler_module_api::testing::TestHost;
    use ever_pinler_projects_api::ProjectId;
    use ever_pinler_test_utils::TEST_NOW;
    use ever_pinler_visibility_api::testing::{NamedBench, named_in_answers};
    use sea_orm::ActiveValue::Set;
    use time::macros::datetime;
    use time::{Duration, OffsetDateTime};

    use super::*;
    use crate::VisibilityModule;
    use crate::tables::kinds::{AnswerSource, Mode, SlotState};
    use crate::tables::tests::{Row, Setup, a_company, add_judged_answer, add_setup, database};

    struct ModuleBench {
        _database: TestDatabase,
        host: TestHost,
    }

    impl ModuleBench {
        async fn new() -> Self {
            let database = database().await;
            let host = TestHost::new(database.app().await);
            Self {
                _database: database,
                host,
            }
        }

        async fn txn(&self, workspace: &Workspace) -> TenantTxn {
            let scope = TenantScope::for_workspace(workspace.id);
            let cx = self.host.context(&VisibilityModule);
            cx.txn(&scope).await.expect("a transaction")
        }
    }

    async fn a_followed(txn: &TenantTxn, project: Uuid, name: &str, kind: CompanyKind) -> Uuid {
        let mut company = a_company(&Row::of(txn, project));
        company.name = Set(name.to_owned());
        company.kind = Set(kind);
        company.insert(txn.conn()).await.expect("a company").id
    }

    /// An answer that came some time after the moment it counts at.
    async fn said(txn: &TenantTxn, setup: &Setup, at: OffsetDateTime, names: &[Uuid]) -> Uuid {
        let answer = add_judged_answer(txn, setup, names).await.expect("kept");
        let row = answer::ActiveModel {
            id: Set(answer),
            asked_at: Set(at),
            received_at: Set(at + Duration::MINUTE),
            ..Default::default()
        };
        row.update(txn.conn()).await.expect("dated");
        answer
    }

    /// Makes a stored answer the answer of a sample that was due earlier than it was asked.
    async fn due(txn: &TenantTxn, setup: &Setup, answer: Uuid, at: OffsetDateTime) {
        let row = Row::of(txn, setup.project);
        let slot = slot::ActiveModel {
            id: Set(row.id),
            workspace_id: Set(row.workspace),
            project_id: Set(row.project),
            prompt_id: Set(setup.prompt),
            engine_id: Set(setup.engine),
            country: Set("US".to_owned()),
            language: Set("en".to_owned()),
            due_at: Set(at),
            state: Set(SlotState::Answered),
            reason: Set(None),
            attempt: Set(1),
            mode: Set(Mode::Fast),
            answer_id: Set(Some(answer)),
            price_estimate: Set(None),
            run_now: Set(false),
            ticket: Set(None),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        };
        let slot = slot.insert(txn.conn()).await.expect("a slot").id;
        let late = at + Duration::minutes(10);
        let row = answer::ActiveModel {
            id: Set(answer),
            slot_id: Set(Some(slot)),
            source: Set(AnswerSource::Sampled),
            source_ref: Set(slot.to_string()),
            asked_at: Set(late),
            received_at: Set(late),
            ..Default::default()
        };
        row.update(txn.conn()).await.expect("of a slot");
    }

    #[async_trait]
    impl NamedBench for ModuleBench {
        fn service(&self) -> Arc<dyn NamedInAnswers> {
            Arc::new(NamedService(self.host.context(&VisibilityModule)))
        }

        async fn seed(&self, workspace: &Workspace) -> ProjectId {
            let txn = self.txn(workspace).await;
            let setup = add_setup(&txn).await.expect("a project");
            let row = company::ActiveModel {
                id: Set(setup.company),
                name: Set("Birch".to_owned()),
                ..Default::default()
            };
            row.update(txn.conn()).await.expect("renamed");
            let birch = setup.company;
            let acme = a_followed(&txn, setup.project, "Acme", CompanyKind::Brand).await;
            let cedar = a_followed(&txn, setup.project, "Cedar", CompanyKind::Competitor).await;
            let morning = datetime!(2026-02-23 10:00 UTC);
            said(&txn, &setup, morning, &[acme, birch]).await;
            let evening = datetime!(2026-02-23 23:55 UTC);
            let late = said(&txn, &setup, evening, &[birch]).await;
            due(&txn, &setup, late, evening).await;
            said(&txn, &setup, datetime!(2026-02-24 12:00 UTC), &[]).await;
            let unread = said(&txn, &setup, datetime!(2026-02-25 12:00 UTC), &[]).await;
            let row = answer::ActiveModel {
                id: Set(unread),
                derived_version: Set(0),
                ..Default::default()
            };
            row.update(txn.conn()).await.expect("not read");
            let last = datetime!(2026-02-26 12:00 UTC);
            said(&txn, &setup, last, &[cedar, birch]).await;
            txn.commit().await.expect("kept");
            ProjectId(setup.project)
        }
    }

    #[tokio::test]
    async fn the_module_counts_who_is_named_as_the_contract_says() {
        named_in_answers(&ModuleBench::new().await).await;
    }

    /// A company found by name and not judged yet counts; one the answer means otherwise does not. An empty answer says
    /// nothing, so it is none.
    #[tokio::test]
    async fn only_a_naming_counts_and_only_of_answers_that_say_something() {
        let bench = ModuleBench::new().await;
        let [workspace, _] = ever_pinler_test_utils::two_workspaces();
        let txn = bench.txn(&workspace).await;
        let setup = add_setup(&txn).await.expect("a project");
        let brand = a_followed(&txn, setup.project, "Acme", CompanyKind::Brand).await;
        let at = datetime!(2026-02-23 10:00 UTC);
        let states = [
            MentionState::Named,
            MentionState::Unjudged,
            MentionState::OtherMeaning,
            MentionState::OtherCompany,
            MentionState::KnowsNothing,
            MentionState::NotNamed,
        ];
        for state in states {
            let answer = said(&txn, &setup, at, &[brand]).await;
            verdict::Entity::update_many()
                .set(verdict::ActiveModel {
                    state: Set(state),
                    recommended: Set(false),
                    tone: Set(None),
                    tone_confidence: Set(None),
                    ..Default::default()
                })
                .filter(verdict::Column::AnswerId.eq(answer))
                .exec(txn.conn())
                .await
                .expect("another state");
        }
        let empty = said(&txn, &setup, at, &[]).await;
        let row = answer::ActiveModel {
            id: Set(empty),
            text: Set(String::new()),
            ..Default::default()
        };
        row.update(txn.conn()).await.expect("an empty answer");
        txn.commit().await.expect("kept");
        let call = ever_pinler_test_utils::call_in(&workspace);
        let asked = NamedSpansAsked {
            projects: vec![ProjectId(setup.project), ProjectId(SystemIds.next())],
            spans: vec![Span::new(at, at + Duration::HOUR)],
        };
        let found = bench.service().named_spans(&call, asked).await;
        let found = found.expect("an answer").remove(0).spans;
        let expected = AnswersNaming {
            answers: 6,
            named: 2,
        };
        assert_eq!(found, [Some(expected)]);
    }
}
