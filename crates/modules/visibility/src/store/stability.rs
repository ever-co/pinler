// SPDX-License-Identifier: Apache-2.0
//! The domains the answers of each prompt cite on each day it was asked.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{QueryOrder, QuerySelect};
use time::Date;

use super::figures::{Days, Filter};
use crate::tables::days::{day_domain, day_pair};

/// The domains of a prompt by day; a day whose answers cite nothing is there without one.
pub(crate) type ByDay = BTreeMap<Uuid, BTreeMap<Date, BTreeSet<String>>>;

/// The days of a filter on which each prompt has answers, with the domains those cite. An engine that declined cites
/// nothing, and that says nothing of the sources: a day of refused answers alone is none.
pub(crate) async fn domains_by_day(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
) -> Result<ByDay, DbErr> {
    let conn = txn.conn();
    let mut found = ByDay::new();
    let asked: Vec<(Uuid, Date)> = day_pair::Entity::find()
        .select_only()
        .column(day_pair::Column::PromptId)
        .column(day_pair::Column::Day)
        .distinct()
        .filter(filter.of_pairs(txn.scope().workspace().uuid(), project, days))
        .filter(Expr::col(day_pair::Column::Answered).gt(Expr::col(day_pair::Column::Refused)))
        .into_tuple()
        .all(conn)
        .await?;
    for (prompt, day) in asked {
        found.entry(prompt).or_default().entry(day).or_default();
    }
    let cited: Vec<(Uuid, Date, String)> = day_domain::Entity::find()
        .select_only()
        .column(day_domain::Column::PromptId)
        .column(day_domain::Column::Day)
        .column(day_domain::Column::Domain)
        .distinct()
        .filter(filter.of_domains(txn.scope().workspace().uuid(), project, days))
        .order_by_asc(day_domain::Column::Day)
        .into_tuple()
        .all(conn)
        .await?;
    for (prompt, day, domain) in cited {
        let days = found.entry(prompt).or_default();
        days.entry(day).or_default().insert(domain);
    }
    Ok(found)
}
