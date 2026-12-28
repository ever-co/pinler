// SPDX-License-Identifier: Apache-2.0
//! Links that open one record: the module that hands out a kind of link says what one opens.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use axum::http::HeaderMap;
use axum::http::header::AUTHORIZATION;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::name::{LinkKind, PartId};
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_core::problem::Problem;
use ever_pinler_public_links_api::{LinkAsked, LinkValue, PublicLinks};

use crate::refusal;

/// Two modules that say they open the same kind of link.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("two modules open the links of the kind {0}")]
pub struct KindTwice(pub LinkKind);

/// Which module opens which kind of link.
#[derive(Clone, Default)]
pub struct LinkBook(BTreeMap<LinkKind, (PartId, Arc<dyn PublicLinks>)>);

impl fmt::Debug for LinkBook {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_set().entries(self.0.keys()).finish()
    }
}

impl LinkBook {
    /// Asks each module for its kinds. A module that does not answer stops the start, as does a kind claimed twice.
    pub async fn of(
        modules: Vec<(PartId, Arc<dyn PublicLinks>)>,
        call: &Call,
    ) -> Answer<Result<Self, KindTwice>> {
        let mut book = BTreeMap::new();
        for (part, module) in modules {
            for kind in module.kinds(call, Nothing {}).await? {
                let opener = (part.clone(), module.clone());
                if book.insert(kind.clone(), opener).is_some() {
                    return Ok(Err(KindTwice(kind)));
                }
            }
        }
        Ok(Ok(Self(book)))
    }

    /// The module that opens the links of a kind.
    #[must_use]
    pub fn opener(&self, kind: &LinkKind) -> Option<&PartId> {
        self.0.get(kind).map(|(part, _)| part)
    }

    /// Who the link a request carries lets in: one record of one workspace. A request without a link asks the module
    /// all the same, so missing, wrong and ended links read alike. `value` is what the request carries, never a key.
    pub(crate) async fn open(
        &self,
        call: &Call,
        kind: &LinkKind,
        value: LinkValue,
    ) -> Answer<Result<Principal, Problem>> {
        let Some((_, module)) = self.0.get(kind) else {
            return Ok(Err(refusal::link_unknown()));
        };
        let asked = LinkAsked {
            kind: kind.clone(),
            value,
        };
        let opened = module.open(call, asked).await?;
        Ok(opened.map(|linked| Principal {
            workspace: linked.workspace,
            caller: Caller::PublicLink {
                kind: kind.clone(),
                record: linked.record,
            },
        }))
    }
}

/// The value after `Bearer `, or nothing. Sessions come in cookies or under their own scheme, which this never reads.
pub(crate) fn sent(headers: &HeaderMap) -> &str {
    let header = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok());
    let value = header.and_then(|value| value.strip_prefix("Bearer "));
    value.unwrap_or_default().trim()
}
