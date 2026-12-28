// SPDX-License-Identifier: Apache-2.0
//! The invitation codes and the links of agency reports. Only their digests are kept, so each is shown once.

use std::fmt::Write as _;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::LinkKind;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, unanswered};
use ever_pinler_http::{ApiResult, random_text};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_public_links_api::{LinkAsked, Linked, PublicLinks};
use sha2::{Digest as _, Sha256};

use super::UNAVAILABLE;
use super::store;
use super::tables::link::{self, Kind};

/// The kind of link that opens an agency report.
pub(crate) const SHARED: LinkKind = LinkKind::from_static("agency-report");

/// How many random bytes a code or a token holds, and how many letters they are.
const BYTES: usize = 32;
const LETTERS: usize = 43;

const fn prefix(kind: Kind) -> &'static str {
    match kind {
        Kind::Invite => "pinv_",
        Kind::Share => "pshr_",
    }
}

/// A new code or token: the text to hand over, and the digest to keep.
pub(crate) struct Token {
    pub(crate) text: String,
    pub(crate) digest: String,
}

impl Token {
    pub(crate) fn of(kind: Kind) -> ApiResult<Self> {
        let text = format!("{}{}", prefix(kind), random_text::<BYTES>()?);
        let digest = digest(&text);
        Ok(Self { text, digest })
    }
}

/// What is kept of a code or a token.
fn digest(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// Whether a text has the form of a code or a token of this kind.
fn is_token(kind: Kind, text: &str) -> bool {
    let letter = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    let rest = text.strip_prefix(prefix(kind));
    rest.is_some_and(|rest| rest.len() == LETTERS && rest.bytes().all(letter))
}

/// What a code or a token opens now, or nothing when it is wrong, ended or replaced.
pub(crate) async fn find(
    cx: &ModuleContext,
    kind: Kind,
    text: &str,
) -> Result<Option<link::Model>, DbErr> {
    if !is_token(kind, text) {
        return Ok(None);
    }
    let txn = cx.db().plain_txn().await?;
    let found = store::opened(txn.conn(), kind, &digest(text), cx.now()).await?;
    txn.commit().await?;
    Ok(found)
}

/// Opens the links of agency reports for the guard.
pub(crate) struct AgencyLinks(pub(crate) ModuleContext);

#[async_trait]
impl PublicLinks for AgencyLinks {
    async fn kinds(&self, _: &Call, _: Nothing) -> Answer<Vec<LinkKind>> {
        Ok(vec![SHARED])
    }

    /// A link that is missing, wrong, ended or replaced reads the same sentence.
    async fn open(&self, _: &Call, asked: LinkAsked) -> Answer<Result<Linked, Problem>> {
        let unavailable = || Ok(Err(Problem::not_found(UNAVAILABLE)));
        if asked.kind != SHARED {
            return unavailable();
        }
        let cx = &self.0;
        let found = find(cx, Kind::Share, asked.value.reveal()).await;
        let Some(link) = found.map_err(unanswered)? else {
            return unavailable();
        };
        let agency = cx.workspaces().get(WorkspaceId(link.workspace_id)).await;
        let Some(workspace) = agency.map_err(unanswered)? else {
            return unavailable();
        };
        Ok(Ok(Linked {
            workspace,
            record: link.report_id,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_and_a_token_have_the_old_forms() {
        for (kind, start) in [(Kind::Invite, "pinv_"), (Kind::Share, "pshr_")] {
            let made = Token::of(kind).unwrap_or_else(|error| panic!("{error:?}"));
            assert!(made.text.starts_with(start), "{start}");
            assert!(is_token(kind, &made.text), "{start}");
            assert_eq!(made.digest.len(), 64);
            assert_eq!(made.digest, digest(&made.text));
        }
    }

    #[test]
    fn any_other_text_is_no_token() {
        let letters = "a".repeat(LETTERS);
        assert!(is_token(Kind::Share, &format!("pshr_{letters}")));
        for wrong in [
            String::new(),
            format!("pinv_{letters}"),
            format!("pshr_{letters}a"),
            format!("pshr_{}", "a".repeat(LETTERS - 1)),
            format!("pshr_{}!", "a".repeat(LETTERS - 1)),
        ] {
            assert!(!is_token(Kind::Share, &wrong), "{wrong}");
        }
    }
}
