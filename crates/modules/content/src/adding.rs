// SPDX-License-Identifier: Apache-2.0
//! Several headlines join the plan at once, each on its own.

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use serde_json::{Map, Value};
use time::OffsetDateTime;

use crate::gate::{Refusal, Rule};
use crate::headlines::{gate, insert};
use crate::planned::{Skipped, added};
use crate::tables::headline;

/// A headline in the plan, or why it did not join.
pub(crate) type Outcome = Result<headline::Model, Skipped>;

/// Checks each headline and keeps those that pass, scheduled in the order given. The answer holds one entry for each.
pub(crate) async fn add(
    txn: &TenantTxn,
    project: ProjectId,
    items: &[Map<String, Value>],
    ids: &dyn IdGenerator,
    now: OffsetDateTime,
) -> Result<Vec<Outcome>, DbErr> {
    let (_, mut gate) = gate(txn, project, None).await?;
    let mut passed = Vec::new();
    let mut checked = Vec::new();
    for item in items {
        let outcome = added(item, &mut gate).map(|headline| {
            let text = headline.headline.clone();
            passed.push(headline);
            text
        });
        checked.push(outcome);
    }
    let mut kept = insert(txn, project, passed, ids, now).await?.into_iter();
    let outcomes = checked.into_iter().map(|checked| {
        let headline = checked?;
        let row = kept.next().flatten();
        row.ok_or_else(|| was_faster(headline))
    });
    Ok(outcomes.collect())
}

/// A request at the same time stored the same headline.
pub(crate) fn was_faster(headline: String) -> Skipped {
    let reason = "Another request added the same headline or slug meanwhile.";
    Skipped {
        headline: Some(headline),
        refusal: Refusal::new(Rule::DuplicateHeadline, reason),
    }
}
