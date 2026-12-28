// SPDX-License-Identifier: Apache-2.0
//! One check of a sent entry: it reads where the pull request, the issue, the registry or the listing page stands,
//! then records it. Every read is a GET, made outside the transaction that records it.

use ever_pinler_core::problem::Problem;
use ever_pinler_destination_api::{CheckAsked, Method};
use ever_pinler_destinations::methods::{NOT_FOLLOWED, follows};
use ever_pinler_http::ApiError;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::{RecordRun, Research, RunId};
use ever_pinler_submissions_api::{ListingTerms, no_profile_for_terms};
use sea_orm::ActiveValue::Set;
use sea_orm::{ColumnTrait, DbErr, EntityTrait, QueryFilter, QueryOrder};
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::build::{Readers, host_failed};
use crate::checks::{
    Decision, Lost, NOT_SENT, Reading, decide, followed, followed_change, removal,
};
use crate::entries::{Happened, detail_of, moved, receipt_of};
use crate::profiles;
use crate::schedule::follow_later;
use crate::tables::{entry, event};
use crate::ways::way_in;

/// The sentence of an entry that moved while it was checked.
const CHANGED: &str = "The submission changed meanwhile. Read it again.";

/// The detail of the latest event of these kinds, as the old detail read.
async fn latest(
    txn: &ever_pinler_db::TenantTxn,
    entry: Uuid,
    kinds: &[&str],
) -> Result<Option<Value>, DbErr> {
    let kinds: Vec<String> = kinds.iter().map(|kind| (*kind).to_owned()).collect();
    let query = event::Entity::find()
        .filter(event::Column::SubmissionId.eq(entry))
        .filter(event::Column::Kind.is_in(kinds));
    let ordered = query
        .order_by_desc(event::Column::CreatedAt)
        .order_by_desc(event::Column::Id);
    let found = ordered.one(txn.conn()).await?;
    Ok(found.as_ref().map(detail_of))
}

impl Readers<'_> {
    /// Reads where the entry stands and records it, as the old check of one entry did. `site` is the destination's own
    /// site, where its listing pages live.
    ///
    /// # Errors
    ///
    /// The old sentence when the entry is not followed or names nothing to read, 502 when a host could not be read,
    /// and a conflict when the entry moved meanwhile.
    pub(crate) async fn follow(
        &self,
        row: entry::Model,
        site: Option<&str>,
    ) -> Result<entry::Model, ApiError> {
        let refused = |sentence: String| Problem::conflict("submission_conflict", sentence);
        let receipt = receipt_of(&row);
        if !followed(receipt.as_ref()).contains(&row.state) {
            return Err(refused(NOT_SENT.to_owned()).into());
        }
        let receipt = receipt.ok_or_else(|| refused(NOT_FOLLOWED.to_owned()))?;
        let change = followed_change(&row.change, &row.destination_id);
        let method = follows(&change, &receipt);
        let is_listing = receipt.kind == "listing";
        let txn = self.cx.txn(&self.scope).await?;
        let on_a_page = is_listing && method == Method::WebForm;
        let profile = if on_a_page {
            profiles::find(&txn, ProjectId::from(row.project_id)).await?
        } else {
            None
        };
        let product = profile.as_ref().map(ListingTerms::of);
        let has_page = on_a_page && site.is_some() && !receipt.url.is_empty();
        if has_page && product.is_none() {
            return Err(no_profile_for_terms().into());
        }
        let kinds: &[&str] = if is_listing {
            &["checked", "linked"]
        } else {
            &["checked"]
        };
        let recorded = latest(&txn, row.id, kinds).await?;
        txn.rollback().await?;
        let sent_to = receipt.url.clone();
        let asked = CheckAsked {
            change,
            receipt,
            site: site.map(str::to_owned),
            product,
            heard: Vec::new(),
        };
        let way = way_in(self.cx, &self.scope, method).await;
        let way = way.ok_or_else(|| refused(NOT_FOLLOWED.to_owned()))?;
        let standing = way.check(self, &asked).await.map_err(host_failed)?;
        let decision = decide(row.state, &sent_to, standing, recorded.as_ref()).map_err(refused)?;
        self.record(row, decision).await
    }

    /// Writes what the check decided, in one transaction with the record of a lost listing.
    async fn record(
        &self,
        row: entry::Model,
        decision: Decision,
    ) -> Result<entry::Model, ApiError> {
        let now = self.cx.now();
        let txn = self.cx.txn(&self.scope).await?;
        let checked = entry::ActiveModel {
            last_checked_at: Set(Some(now)),
            error: Set(None),
            ..Default::default()
        };
        let lost = decision.removes();
        let (change, happened) = match decision {
            Decision::Noted(error) => {
                let saved = noted(&txn, &row, error, now).await?.unwrap_or(row);
                follow_later(self.cx, &txn, &saved).await?;
                txn.commit().await?;
                return Ok(saved);
            }
            Decision::Moved {
                state,
                reason,
                url,
                reading,
            } => {
                let change = entry::ActiveModel {
                    state: Set(state),
                    ..checked
                };
                // A thread back to waiting has no reason, which the old detail kept as null.
                let unexplained = reason.is_none();
                let mut happened = Happened::new("checked")
                    .from(row.state)
                    .checked(reason, url);
                if unexplained {
                    happened = happened.with("reason", Value::Null);
                }
                (change, read_into(happened, reading))
            }
            Decision::Linked { url, reading } => {
                let happened = Happened::new("linked").checked(None, url);
                (checked, read_into(happened, reading))
            }
        };
        let url = happened.url.clone().unwrap_or_default();
        let reason = happened.reason.clone().unwrap_or_default();
        let saved = moved(&txn, &row, change, happened, self.cx.ids().next(), now).await?;
        let saved = saved.ok_or_else(|| Problem::conflict("submission_conflict", CHANGED))?;
        if lost {
            let entry = row.id.to_string();
            let gone = Lost {
                project: ProjectId::from(row.project_id),
                entry: &entry,
                destination: &row.destination_id,
                url: &url,
                reason: &reason,
            };
            let record = removal(gone, RunId(self.cx.ids().next()), now);
            self.keep(&txn, record).await?;
        }
        follow_later(self.cx, &txn, &saved).await?;
        txn.commit().await?;
        Ok(saved)
    }

    /// Keeps a lost listing as a run of the research, when the installation has it.
    async fn keep(
        &self,
        txn: &ever_pinler_db::TenantTxn,
        record: RecordRun,
    ) -> Result<(), ApiError> {
        let Ok(research) = self.cx.service::<dyn Research>(&self.scope).await else {
            return Ok(());
        };
        research.record(&self.call, txn, record).await??;
        Ok(())
    }
}

fn read_into(happened: Happened, reading: Reading) -> Happened {
    let link = reading.link.map(|link| link.map(|link| json!(link)));
    happened.read(link, reading.indexable)
}

/// Notes the time of the check and its error, without an event, while the entry stays in the state it was read in.
async fn noted(
    txn: &ever_pinler_db::TenantTxn,
    row: &entry::Model,
    error: Option<String>,
    now: OffsetDateTime,
) -> Result<Option<entry::Model>, DbErr> {
    let change = entry::ActiveModel {
        last_checked_at: Set(Some(now)),
        error: Set(error),
        ..Default::default()
    };
    let update = entry::Entity::update_many().set(change);
    let this_one = update.filter(entry::Column::Id.eq(row.id));
    let same_state = this_one.filter(entry::Column::State.eq(row.state));
    let saved = same_state.exec(txn.conn()).await?;
    if saved.rows_affected == 0 {
        return Ok(None);
    }
    entry::Entity::find_by_id(row.id).one(txn.conn()).await
}
