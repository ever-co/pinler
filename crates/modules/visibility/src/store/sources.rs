// SPDX-License-Identifier: Apache-2.0
//! The domains and pages the answers of a filter cite, counted from the day tables, and whose domains they are. A domain
//! belongs to a company from the moment it is marked, for every day there is.

use std::collections::BTreeMap;

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _, OnConflict, Query};
use sea_orm::{Condition, FromQueryResult, JoinType, QueryOrder, QuerySelect};
use time::OffsetDateTime;

use crate::store::browse::{of_days, to_slot};
use crate::store::figures::{Days, Filter, sum};
use crate::tables::answers::{answer, citation};
use crate::tables::days::day_domain;
use crate::tables::kinds::DomainKind;
use crate::tables::setup::company_domain;

/// What the answers of a period cite of one domain.
#[derive(Debug, Clone, Default, PartialEq, Eq, FromQueryResult)]
pub(crate) struct DomainSum {
    pub(crate) domain: String,
    pub(crate) citations: i64,
    pub(crate) answers: i64,
    pub(crate) place_sum: i64,
    pub(crate) prompts: i64,
}

/// The cited domains of a filter in a period, the most cited first.
pub(crate) async fn domains_cited(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
) -> Result<Vec<DomainSum>, DbErr> {
    day_domain::Entity::find()
        .select_only()
        .column(day_domain::Column::Domain)
        .column_as(sum(day_domain::Column::Citations), "citations")
        .column_as(sum(day_domain::Column::Answers), "answers")
        .column_as(sum(day_domain::Column::PlaceSum), "place_sum")
        .column_as(
            Expr::col(day_domain::Column::PromptId).count_distinct(),
            "prompts",
        )
        .filter(filter.of_domains(txn.scope().workspace().uuid(), project, days))
        .group_by(day_domain::Column::Domain)
        .order_by_desc(sum(day_domain::Column::Citations))
        .order_by_asc(day_domain::Column::Domain)
        .into_model::<DomainSum>()
        .all(txn.conn())
        .await
}

/// One cited page of a domain.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub(crate) struct PageSum {
    pub(crate) page_key: String,
    pub(crate) url: String,
    pub(crate) title: Option<String>,
    pub(crate) citations: i64,
    pub(crate) prompts: i64,
}

/// The most cited pages of a domain in the answers still kept.
pub(crate) async fn pages_cited(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
    domain: &str,
    most: u64,
) -> Result<Vec<PageSum>, DbErr> {
    let citations = Expr::col((citation::Entity, citation::Column::Id)).count();
    citation::Entity::find()
        .select_only()
        .column(citation::Column::PageKey)
        .column_as(
            Expr::col((citation::Entity, citation::Column::Url)).min(),
            "url",
        )
        .column_as(
            Expr::col((citation::Entity, citation::Column::Title)).max(),
            "title",
        )
        .column_as(citations.clone(), "citations")
        .column_as(
            Expr::col((answer::Entity, answer::Column::PromptId)).count_distinct(),
            "prompts",
        )
        .join(
            JoinType::InnerJoin,
            citation::Entity::belongs_to(answer::Entity)
                .from(citation::Column::AnswerId)
                .to(answer::Column::Id)
                .into(),
        )
        .join(JoinType::LeftJoin, to_slot())
        .filter(citation::Column::ProjectId.eq(project))
        .filter(citation::Column::Domain.eq(domain))
        .filter(of_days(days))
        .filter(filter.of_answers(txn.scope().workspace().uuid(), project))
        .group_by(citation::Column::PageKey)
        .order_by_desc(citations)
        .order_by_asc(citation::Column::PageKey)
        .limit(most)
        .into_model::<PageSum>()
        .all(txn.conn())
        .await
}

/// Of the answers still kept: how many cite any page, and how many cite one of exactly these domains.
pub(crate) async fn answers_citing(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
    own: &[String],
) -> Result<(u64, u64), DbErr> {
    let citing = |only: Option<&[String]>| {
        let mut cited = Query::select();
        cited
            .column(citation::Column::AnswerId)
            .from(citation::Entity)
            .and_where(citation::Column::ProjectId.eq(project));
        if let Some(only) = only {
            cited.and_where(citation::Column::Domain.is_in(only.iter().map(String::as_str)));
        }
        answer::Entity::find()
            .join(JoinType::LeftJoin, to_slot())
            .filter(answer::Column::ProjectId.eq(project))
            .filter(of_days(days))
            .filter(filter.of_answers(txn.scope().workspace().uuid(), project))
            .filter(answer::Column::Id.in_subquery(cited))
            .count(txn.conn())
    };
    let any = citing(None).await?;
    let ours = if own.is_empty() {
        0
    } else {
        citing(Some(own)).await?
    };
    Ok((any, ours))
}

/// A citation of one of these domains or of a name below it.
pub(super) fn below(domains: &[String]) -> Condition {
    domains.iter().fold(Condition::any(), |found, domain| {
        found
            .add(citation::Column::Domain.eq(domain))
            .add(citation::Column::Domain.ends_with(format!(".{domain}")))
    })
}

/// The company each marked domain belongs to.
pub(crate) async fn owners(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<BTreeMap<String, Uuid>, DbErr> {
    let marked = company_domain::Entity::find()
        .filter(company_domain::Column::ProjectId.eq(project))
        .all(txn.conn())
        .await?;
    Ok(marked
        .into_iter()
        .map(|one| (one.domain, one.company_id))
        .collect())
}

/// What holds for a cited domain: what was said of the domain itself, or of the longest one above it.
pub(crate) fn said_of<'a, T>(said: &'a BTreeMap<String, T>, domain: &str) -> Option<&'a T> {
    nearest(said, domain).map(|(_, found)| found)
}

/// The domain it was said of, with what was said: the domain itself, or the longest one above it.
pub(crate) fn nearest<'a, T>(
    said: &'a BTreeMap<String, T>,
    domain: &str,
) -> Option<(&'a str, &'a T)> {
    let mut name = domain;
    loop {
        if let Some((known, found)) = said.get_key_value(name) {
            return Some((known.as_str(), found));
        }
        name = name.split_once('.')?.1;
    }
}

/// Gives a domain to a company, or takes it from the one it belongs to.
pub(crate) async fn mark(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    domain: &str,
    company: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let Some(company) = company else {
        company_domain::Entity::delete_many()
            .filter(company_domain::Column::ProjectId.eq(project))
            .filter(company_domain::Column::Domain.eq(domain))
            .exec(txn.conn())
            .await?;
        return Ok(());
    };
    let again = OnConflict::columns([
        company_domain::Column::WorkspaceId,
        company_domain::Column::ProjectId,
        company_domain::Column::Domain,
    ])
    .update_columns([
        company_domain::Column::CompanyId,
        company_domain::Column::UpdatedAt,
    ])
    .to_owned();
    company_domain::Entity::insert(company_domain::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project),
        company_id: Set(company),
        domain: Set(domain.to_owned()),
        kind: Set(DomainKind::Site),
        created_at: Set(now),
        updated_at: Set(now),
    })
    .on_conflict(again)
    .exec_without_returning(txn.conn())
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_domain_belongs_to_the_company_of_the_longest_name_above_it() {
        let (brand, other) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let owners = BTreeMap::from([
            ("acme.example.com".to_owned(), brand),
            ("shop.acme.example.com".to_owned(), other),
        ]);
        assert_eq!(said_of(&owners, "acme.example.com"), Some(&brand));
        assert_eq!(said_of(&owners, "www.acme.example.com"), Some(&brand));
        assert_eq!(said_of(&owners, "eu.shop.acme.example.com"), Some(&other));
        assert_eq!(said_of(&owners, "notacme.example.com"), None);
        assert_eq!(
            nearest(&owners, "eu.shop.acme.example.com"),
            Some(("shop.acme.example.com", &other)),
            "and says which name that is"
        );
    }
}
