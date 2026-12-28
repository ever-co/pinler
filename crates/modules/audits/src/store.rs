// SPDX-License-Identifier: Apache-2.0
//! Writes the pages, links and issues of a crawl in batches, and reads them back.

use std::collections::{BTreeMap, HashSet};

use ever_pinler_audit_rule_api::{Issue, Page, SiteCheck, SitePage};
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use sea_orm::{ActiveValue, QueryOrder, QuerySelect};
use serde::Serialize;

use crate::ideas::LinkIdea;
use crate::tables::issue::Change;
use crate::tables::{crawl, idea, issue, link, page};

/// Rows of one insert, below the limit of bound values of the database.
const BATCH: usize = 500;
/// The most links to pages of the site kept for one page. The links between pages are what the rules of the site
/// compare, so a page keeps many.
const MOST_LINKS_INSIDE: usize = 1_000;
/// The most links to other sites kept for one page.
const MOST_LINKS_AWAY: usize = 100;
/// The crawls of one site whose links are kept: the links of older crawls are let go when a crawl ends. Their pages
/// and issues stay.
pub(crate) const CRAWLS_WITH_LINKS: u64 = 3;

/// The name of a value as it is written in JSON, such as the outcome of a page.
pub(crate) fn name_of(value: &impl Serialize) -> String {
    let written = serde_json::to_value(value).ok();
    let name = written.as_ref().and_then(serde_json::Value::as_str);
    name.unwrap_or_default().to_owned()
}

fn small(value: impl TryInto<i32>) -> i32 {
    value.try_into().unwrap_or(i32::MAX)
}

/// Writes the pages of a round after those the crawl has, with their links.
pub(crate) async fn add_pages(
    txn: &TenantTxn,
    crawl: &crawl::Model,
    pages: &[Page],
) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let mut rows = Vec::with_capacity(pages.len());
    let mut links = Vec::new();
    for (offset, read) in pages.iter().enumerate() {
        let place = crawl.pages.saturating_add(small(offset));
        let line = SitePage::of(read);
        let line = SitePage {
            links: Vec::new(),
            ..line
        };
        let document = read.document.as_ref();
        let words = document.map_or(0, |document| document.text.words);
        let links_out = document.map_or(0, |document| document.links.len());
        rows.push(page::ActiveModel {
            workspace_id: ActiveValue::Set(workspace),
            crawl_id: ActiveValue::Set(crawl.id),
            place: ActiveValue::Set(place),
            asked: ActiveValue::Set(read.asked.to_string()),
            address: ActiveValue::Set(read.address.to_string()),
            status: ActiveValue::Set(read.answer.as_ref().map(|answer| i32::from(answer.status))),
            outcome: ActiveValue::Set(name_of(&read.outcome)),
            depth: ActiveValue::Set(read.depth.map(i32::from)),
            title: ActiveValue::Set(line.title.clone()),
            words: ActiveValue::Set(small(words)),
            first_byte_ms: ActiveValue::Set(
                read.answer
                    .as_ref()
                    .map(|answer| small(answer.first_byte_ms)),
            ),
            bytes: ActiveValue::Set(
                read.answer
                    .as_ref()
                    .map(|answer| i64::try_from(answer.bytes).unwrap_or(i64::MAX)),
            ),
            links_out: ActiveValue::Set(small(links_out)),
            links_in: ActiveValue::Set(0),
            line: ActiveValue::Set(
                serde_json::to_value(&line).map_err(|error| DbErr::Custom(error.to_string()))?,
            ),
        });
        let mut seen = HashSet::new();
        let (mut inside, mut away) = (0, 0);
        for found in document.iter().flat_map(|document| &document.links) {
            let (kept, most) = if found.is_inside {
                (&mut inside, MOST_LINKS_INSIDE)
            } else {
                (&mut away, MOST_LINKS_AWAY)
            };
            if *kept == most || !seen.insert(found.address.as_str()) {
                continue;
            }
            *kept += 1;
            links.push(link::ActiveModel {
                workspace_id: ActiveValue::Set(workspace),
                crawl_id: ActiveValue::Set(crawl.id),
                from_place: ActiveValue::Set(place),
                to_address: ActiveValue::Set(found.address.to_string()),
                inside: ActiveValue::Set(found.is_inside),
                anchor: ActiveValue::Set(found.anchor.clone()),
                place: ActiveValue::Set(name_of(&found.place)),
                nofollow: ActiveValue::Set(found.nofollow),
            });
        }
    }
    insert_pages(txn, rows).await?;
    insert_links(txn, links).await
}

async fn insert_pages(txn: &TenantTxn, rows: Vec<page::ActiveModel>) -> Result<(), DbErr> {
    let mut rows = rows.into_iter().peekable();
    while rows.peek().is_some() {
        let batch: Vec<_> = rows.by_ref().take(BATCH).collect();
        page::Entity::insert_many(batch)
            .exec_without_returning(txn.conn())
            .await?;
    }
    Ok(())
}

async fn insert_links(txn: &TenantTxn, rows: Vec<link::ActiveModel>) -> Result<(), DbErr> {
    let mut rows = rows.into_iter().peekable();
    while rows.peek().is_some() {
        let batch: Vec<_> = rows.by_ref().take(BATCH).collect();
        link::Entity::insert_many(batch)
            .exec_without_returning(txn.conn())
            .await?;
    }
    Ok(())
}

/// Writes issues as new. A second issue with the same key, from another set of rules, is left out.
pub(crate) async fn add_issues(
    txn: &TenantTxn,
    crawl: Uuid,
    issues: &[Issue],
) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for found in issues {
        let key = found.key();
        if !seen.insert(key.clone()) {
            continue;
        }
        let related: Vec<String> = found.related.iter().map(ToString::to_string).collect();
        rows.push(issue::ActiveModel {
            workspace_id: ActiveValue::Set(workspace),
            crawl_id: ActiveValue::Set(crawl),
            key: ActiveValue::Set(key),
            rule: ActiveValue::Set(found.rule.clone()),
            severity: ActiveValue::Set(found.severity.name().to_owned()),
            address: ActiveValue::Set(found.address.to_string()),
            part: ActiveValue::Set(found.part.clone()),
            evidence: ActiveValue::Set(found.evidence.clone()),
            related: ActiveValue::Set(serde_json::Value::from(related)),
            change: ActiveValue::Set(Change::New),
        });
    }
    let mut rows = rows.into_iter().peekable();
    while rows.peek().is_some() {
        let batch: Vec<_> = rows.by_ref().take(BATCH).collect();
        let insert = issue::Entity::insert_many(batch).on_conflict_do_nothing();
        insert.exec_without_returning(txn.conn()).await?;
    }
    Ok(())
}

fn of_crawl<E: EntityTrait>(
    select: Select<E>,
    txn: &TenantTxn,
    crawl: Uuid,
    workspace: E::Column,
    id: E::Column,
) -> Select<E> {
    select
        .filter(workspace.eq(txn.scope().workspace().uuid()))
        .filter(id.eq(crawl))
}

/// Every page of a crawl in the order it was read.
pub(crate) async fn pages(txn: &TenantTxn, crawl: Uuid) -> Result<Vec<page::Model>, DbErr> {
    let select = of_crawl(
        page::Entity::find(),
        txn,
        crawl,
        page::Column::WorkspaceId,
        page::Column::CrawlId,
    );
    select
        .order_by_asc(page::Column::Place)
        .all(txn.conn())
        .await
}

/// The links of a crawl to addresses of the site.
pub(crate) async fn inside_links(
    txn: &TenantTxn,
    crawl: Uuid,
) -> Result<Vec<(i32, String)>, DbErr> {
    let select = of_crawl(
        link::Entity::find(),
        txn,
        crawl,
        link::Column::WorkspaceId,
        link::Column::CrawlId,
    );
    let select = select.filter(link::Column::Inside.eq(true)).select_only();
    let select = select
        .column(link::Column::FromPlace)
        .column(link::Column::ToAddress);
    select.into_tuple().all(txn.conn()).await
}

/// Every issue of a crawl.
pub(crate) async fn issues(txn: &TenantTxn, crawl: Uuid) -> Result<Vec<issue::Model>, DbErr> {
    let select = of_crawl(
        issue::Entity::find(),
        txn,
        crawl,
        issue::Column::WorkspaceId,
        issue::Column::CrawlId,
    );
    select
        .order_by_asc(issue::Column::Key)
        .all(txn.conn())
        .await
}

/// The keys of the issues a crawl still found: those that are not fixed.
pub(crate) async fn open_keys(txn: &TenantTxn, crawl: Uuid) -> Result<HashSet<String>, DbErr> {
    let select = of_crawl(
        issue::Entity::find(),
        txn,
        crawl,
        issue::Column::WorkspaceId,
        issue::Column::CrawlId,
    );
    let select = select
        .filter(issue::Column::Change.ne(Change::Fixed))
        .select_only()
        .column(issue::Column::Key);
    let keys: Vec<String> = select.into_tuple().all(txn.conn()).await?;
    Ok(keys.into_iter().collect())
}

/// Writes how many pages of the site link to each page.
pub(crate) async fn set_links_in(
    txn: &TenantTxn,
    crawl: Uuid,
    site: &SiteCheck,
) -> Result<(), DbErr> {
    let mut counts = vec![0i32; site.pages.len()];
    for page in &site.pages {
        for to in &page.links {
            if let Some(count) = counts.get_mut(*to as usize) {
                *count += 1;
            }
        }
    }
    let mut by_count: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
    for (place, count) in counts.into_iter().enumerate() {
        if count > 0 {
            by_count.entry(count).or_default().push(small(place));
        }
    }
    for (count, places) in by_count {
        for chunk in places.chunks(BATCH) {
            page::Entity::update_many()
                .col_expr(page::Column::LinksIn, Expr::value(count))
                .filter(page::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
                .filter(page::Column::CrawlId.eq(crawl))
                .filter(page::Column::Place.is_in(chunk.iter().copied()))
                .exec(txn.conn())
                .await?;
        }
    }
    Ok(())
}

/// Lets go the links of the crawls of the same site that are older than the last few that ended.
pub(crate) async fn let_old_links_go(txn: &TenantTxn, crawl: &crawl::Model) -> Result<(), DbErr> {
    let mut older = crawl::Entity::find()
        .select_only()
        .column(crawl::Column::Id)
        .filter(crawl::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(crawl::Column::Start.eq(crawl.start.clone()))
        .filter(crawl::Column::EndedAt.is_not_null())
        .filter(crawl::Column::CreatedAt.lt(crawl.created_at))
        .order_by_desc(crawl::Column::CreatedAt)
        .order_by_desc(crawl::Column::Id)
        .offset(CRAWLS_WITH_LINKS - 1);
    older = match crawl.project_id {
        Some(project) => older.filter(crawl::Column::ProjectId.eq(project)),
        None => older.filter(crawl::Column::ProjectId.is_null()),
    };
    let older: Vec<Uuid> = older.into_tuple().all(txn.conn()).await?;
    for chunk in older.chunks(BATCH) {
        link::Entity::delete_many()
            .filter(link::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(link::Column::CrawlId.is_in(chunk.iter().copied()))
            .exec(txn.conn())
            .await?;
    }
    Ok(())
}

/// Writes the ideas for links of a crawl, in their order.
pub(crate) async fn add_ideas(
    txn: &TenantTxn,
    crawl: Uuid,
    ideas: &[LinkIdea],
) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let mut rows = Vec::with_capacity(ideas.len());
    for (place, found) in ideas.iter().enumerate() {
        rows.push(idea::ActiveModel {
            workspace_id: ActiveValue::Set(workspace),
            crawl_id: ActiveValue::Set(crawl),
            place: ActiveValue::Set(small(place)),
            from_address: ActiveValue::Set(found.from.to_string()),
            to_address: ActiveValue::Set(found.to.to_string()),
            shared: ActiveValue::Set(serde_json::Value::from(found.shared.clone())),
        });
    }
    let mut rows = rows.into_iter().peekable();
    while rows.peek().is_some() {
        let batch: Vec<_> = rows.by_ref().take(BATCH).collect();
        idea::Entity::insert_many(batch)
            .exec_without_returning(txn.conn())
            .await?;
    }
    Ok(())
}

/// Marks the issues the crawl before found too.
pub(crate) async fn mark_open(txn: &TenantTxn, crawl: Uuid, keys: &[String]) -> Result<(), DbErr> {
    for chunk in keys.chunks(BATCH) {
        issue::Entity::update_many()
            .col_expr(issue::Column::Change, Expr::value(Change::Open))
            .filter(issue::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(issue::Column::CrawlId.eq(crawl))
            .filter(issue::Column::Key.is_in(chunk.iter().cloned()))
            .exec(txn.conn())
            .await?;
    }
    Ok(())
}

/// Writes the issues of the crawl before that this one no longer finds, as fixed.
pub(crate) async fn add_fixed(
    txn: &TenantTxn,
    crawl: Uuid,
    gone: Vec<issue::Model>,
) -> Result<(), DbErr> {
    let rows = gone.into_iter().map(|before| {
        let mut row = issue::ActiveModel::from(before).reset_all();
        row.crawl_id = ActiveValue::Set(crawl);
        row.change = ActiveValue::Set(Change::Fixed);
        row
    });
    let mut rows = rows.peekable();
    while rows.peek().is_some() {
        let batch: Vec<_> = rows.by_ref().take(BATCH).collect();
        let insert = issue::Entity::insert_many(batch).on_conflict_do_nothing();
        insert.exec_without_returning(txn.conn()).await?;
    }
    Ok(())
}
