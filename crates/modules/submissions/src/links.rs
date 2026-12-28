// SPDX-License-Identifier: Apache-2.0
//! The links a project hands out: a read-only link to its results report, and the id of its listing badge. A new link
//! replaces the previous one of its kind at once. Only the digest of a report token is kept, so the token is shown once.

use std::fmt::Write as _;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::LinkKind;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::TenantTxn;
use ever_pinler_db::unanswered;
use ever_pinler_http::{ApiResult, random_text};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_public_links_api::{LinkAsked, Linked, PublicLinks};
use sea_orm::ActiveValue::Set;
use sea_orm::{ColumnTrait as _, DbErr, EntityTrait as _, QueryFilter as _};
use sha2::{Digest as _, Sha256};
use time::{Duration, OffsetDateTime};

use crate::tables::kinds::LinkUse;
use crate::tables::link;

/// The kind of link that opens a project's results report.
pub(crate) const REPORT: LinkKind = LinkKind::from_static("submission-report");
/// What every wrong, ended or replaced report link reads.
pub(crate) const REPORT_UNAVAILABLE: &str = "Shared report is unavailable.";
/// What every unknown, replaced or turned off badge reads.
pub(crate) const BADGE_UNAVAILABLE: &str = "Listing badge is unavailable.";
/// How long a report link works when the person names no time.
pub(crate) const DEFAULT_SHARE_HOURS: u32 = 168;
/// The longest a report link may work.
pub(crate) const LONGEST_SHARE_HOURS: u32 = 720;

const TOKEN_PREFIX: &str = "pssr_";
const TOKEN_BYTES: usize = 32;
const TOKEN_LENGTH: usize = 43;
const BADGE_PREFIX: &str = "plb_";
const BADGE_BYTES: usize = 16;
const BADGE_LENGTH: usize = 22;

/// The link of one kind a project has, if any.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
    kind: LinkUse,
) -> Result<Option<link::Model>, DbErr> {
    link::Entity::find()
        .filter(link::Column::ProjectId.eq(project.uuid()))
        .filter(link::Column::Kind.eq(kind))
        .one(txn.conn())
        .await
}

/// A new link of a kind for the project, in place of the one it had.
pub(crate) struct NewLink {
    pub(crate) kind: LinkUse,
    pub(crate) secret: String,
    pub(crate) expires_at: Option<OffsetDateTime>,
}

/// Puts a new link in place of the project's link of the same kind, and gives the row it wrote.
pub(crate) async fn replace(
    cx: &ModuleContext,
    txn: &TenantTxn,
    workspace: WorkspaceId,
    project: ProjectId,
    new: NewLink,
) -> Result<link::Model, DbErr> {
    remove(txn, project, new.kind).await?;
    let row = link::ActiveModel {
        id: Set(cx.ids().next()),
        workspace_id: Set(workspace.uuid()),
        project_id: Set(project.uuid()),
        kind: Set(new.kind),
        secret: Set(new.secret),
        expires_at: Set(new.expires_at),
        created_at: Set(cx.now()),
    };
    link::Entity::insert(row)
        .exec_with_returning(txn.conn())
        .await
}

/// Stops the project's link of a kind at once.
pub(crate) async fn remove(
    txn: &TenantTxn,
    project: ProjectId,
    kind: LinkUse,
) -> Result<(), DbErr> {
    link::Entity::delete_many()
        .filter(link::Column::ProjectId.eq(project.uuid()))
        .filter(link::Column::Kind.eq(kind))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// A report link that works until a time: the token to hand over, and the digest to keep.
pub(crate) struct ReportToken {
    pub(crate) token: String,
    pub(crate) digest: String,
}

/// A new token for a report link.
pub(crate) fn report_token() -> ApiResult<ReportToken> {
    let token = format!("{TOKEN_PREFIX}{}", random_text::<TOKEN_BYTES>()?);
    let digest = digest(&token);
    Ok(ReportToken { token, digest })
}

/// A new public id for a badge.
pub(crate) fn badge_id() -> ApiResult<String> {
    Ok(format!("{BADGE_PREFIX}{}", random_text::<BADGE_BYTES>()?))
}

/// When a report link made now for so many hours stops working.
pub(crate) fn expiry(now: OffsetDateTime, hours: u32) -> OffsetDateTime {
    now + Duration::hours(i64::from(hours))
}

/// Whether a report link still works.
pub(crate) fn is_current(row: &link::Model, now: OffsetDateTime) -> bool {
    row.expires_at.is_some_and(|ends| ends > now)
}

/// Whether a text has the form of a report token.
pub(crate) fn is_report_token(text: &str) -> bool {
    text.strip_prefix(TOKEN_PREFIX)
        .is_some_and(|rest| rest.len() == TOKEN_LENGTH && rest.chars().all(is_base64url))
}

/// Whether a text has the form of a badge id.
pub(crate) fn is_badge_id(text: &str) -> bool {
    text.strip_prefix(BADGE_PREFIX)
        .is_some_and(|rest| rest.len() == BADGE_LENGTH && rest.chars().all(is_base64url))
}

const fn is_base64url(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '-' || character == '_'
}

/// The digest a report token is kept as.
fn digest(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    digest.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// The project and workspace of a link, read before anyone knows the workspace.
pub(crate) async fn owner_of(
    cx: &ModuleContext,
    kind: LinkUse,
    secret: &str,
) -> Result<Option<link::Model>, DbErr> {
    let txn = cx.db().plain_txn().await?;
    let found = link::Entity::find()
        .filter(link::Column::Kind.eq(kind))
        .filter(link::Column::Secret.eq(secret))
        .one(txn.conn())
        .await?;
    txn.commit().await?;
    Ok(found)
}

/// Opens the report links of this module for the guard.
pub(crate) struct SubmissionLinks(pub(crate) ModuleContext);

#[async_trait]
impl PublicLinks for SubmissionLinks {
    async fn kinds(&self, _: &Call, _: Nothing) -> Answer<Vec<LinkKind>> {
        Ok(vec![REPORT])
    }

    /// A link that is missing, wrong, ended or replaced reads the same sentence.
    async fn open(&self, _: &Call, asked: LinkAsked) -> Answer<Result<Linked, Problem>> {
        let unavailable = || Ok(Err(Problem::not_found(REPORT_UNAVAILABLE)));
        let sent = asked.value.reveal();
        if asked.kind != REPORT || !is_report_token(sent) {
            return unavailable();
        }
        let cx = &self.0;
        let found = owner_of(cx, LinkUse::Report, &digest(sent)).await;
        let Some(row) = found.map_err(unanswered)? else {
            return unavailable();
        };
        if !is_current(&row, cx.now()) {
            return unavailable();
        }
        let workspace = cx.workspaces().get(WorkspaceId(row.workspace_id)).await;
        let Some(workspace) = workspace.map_err(unanswered)? else {
            return unavailable();
        };
        Ok(Ok(Linked {
            workspace,
            record: row.project_id,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_token_and_a_badge_id_have_the_old_forms() {
        let made = report_token().unwrap_or_else(|error| panic!("{error:?}"));
        assert!(is_report_token(&made.token), "{}", made.token);
        assert_eq!(made.digest.len(), 64);
        assert_eq!(made.digest, digest(&made.token));
        let badge = badge_id().unwrap_or_else(|error| panic!("{error:?}"));
        assert!(is_badge_id(&badge), "{badge}");
        assert!(!is_badge_id("plb_aaaa"));
        assert!(!is_badge_id("anything"));
        assert!(!is_report_token(&format!("pssr_{}", "a".repeat(42))));
        assert!(!is_report_token(&format!("pssr_{}!", "a".repeat(42))));
    }

    #[test]
    fn a_report_link_works_until_its_hours_end() {
        let now = OffsetDateTime::UNIX_EPOCH;
        let ends = expiry(now, DEFAULT_SHARE_HOURS);
        assert_eq!(ends - now, Duration::hours(168));
        let row = link::Model {
            id: uuid::Uuid::nil(),
            workspace_id: uuid::Uuid::nil(),
            project_id: uuid::Uuid::nil(),
            kind: LinkUse::Report,
            secret: String::new(),
            expires_at: Some(ends),
            created_at: now,
        };
        assert!(is_current(&row, ends - Duration::seconds(1)));
        assert!(!is_current(&row, ends));
    }
}
