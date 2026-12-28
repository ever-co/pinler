// SPDX-License-Identifier: Apache-2.0
//! What the operations about the proof of a site answer.

use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::store::proofs::Kept;
use crate::tables::ownership::Method;

/// Whether the people of a workspace run the site of a project, and how they show it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ProjectOwnership)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OwnershipView {
    domain: String,
    /// Stands in the record and in the tag. It is made at the first read and never changes.
    token: String,
    record: ProofRecord,
    /// The tag to put in the head of the home page.
    meta_tag: String,
    verified: bool,
    #[schema(required = true)]
    method: Option<ProofMethod>,
    /// Since when the proof has held without a break.
    #[schema(required = true)]
    #[serde(with = "ever_pinler_core::moment::option")]
    verified_at: Option<OffsetDateTime>,
    #[schema(required = true)]
    #[serde(with = "ever_pinler_core::moment::option")]
    checked_at: Option<OffsetDateTime>,
    /// When a check last found the proof. When it is older than `checkedAt`, the last check could not look, and the
    /// proof stands as it was.
    #[schema(required = true)]
    #[serde(with = "ever_pinler_core::moment::option")]
    last_seen_at: Option<OffsetDateTime>,
    /// What the last check missed, for the record and then for the tag, or why it could not look.
    problems: Vec<String>,
}

/// The record to add to the domain.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ProofRecord {
    #[serde(rename = "type")]
    kind: RecordType,
    host: String,
    /// `pinler-site-verification=` followed by the token.
    value: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) enum RecordType {
    #[serde(rename = "TXT")]
    Txt,
}

/// What proved it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ProofMethod {
    /// The record.
    Dns,
    /// The tag.
    Meta,
}

impl OwnershipView {
    /// What is kept about a site, beside the record and the tag that prove it.
    pub(crate) fn new(domain: String, kept: Kept, record: String, tag: String) -> Self {
        let record = ProofRecord {
            kind: RecordType::Txt,
            host: domain.clone(),
            value: record,
        };
        Self {
            domain,
            token: kept.token,
            record,
            meta_tag: tag,
            verified: kept.proven_at.is_some(),
            method: kept.method.map(ProofMethod::from),
            verified_at: kept.proven_at,
            checked_at: kept.checked_at,
            last_seen_at: kept.seen_at,
            problems: kept.problems,
        }
    }
}

impl From<Method> for ProofMethod {
    fn from(method: Method) -> Self {
        match method {
            Method::Dns => Self::Dns,
            Method::Meta => Self::Meta,
        }
    }
}
