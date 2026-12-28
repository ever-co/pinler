// SPDX-License-Identifier: Apache-2.0
//! For tests: links in memory.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::name::LinkKind;
use ever_pinler_core::problem::Problem;

use crate::{LinkAsked, Linked, PublicLinks};

/// The links of one kind, kept in memory. A copy shares the same links.
#[derive(Debug, Clone)]
pub struct FakeLinks {
    kind: LinkKind,
    refusal: String,
    links: Arc<Mutex<BTreeMap<String, Linked>>>,
}

impl FakeLinks {
    /// No link of this kind yet. `refusal` is the sentence of the module for every link that opens nothing.
    #[must_use]
    pub fn new(kind: LinkKind, refusal: impl Into<String>) -> Self {
        Self {
            kind,
            refusal: refusal.into(),
            links: Arc::default(),
        }
    }

    /// Hands out a link with this value.
    pub fn hand_out(&self, value: &str, linked: Linked) {
        let mut links = self.links.lock().unwrap_or_else(PoisonError::into_inner);
        links.insert(value.to_owned(), linked);
    }

    /// Ends a link, as when it is replaced or runs out.
    pub fn end(&self, value: &str) {
        let mut links = self.links.lock().unwrap_or_else(PoisonError::into_inner);
        links.remove(value);
    }
}

#[async_trait]
impl PublicLinks for FakeLinks {
    async fn kinds(&self, _: &Call, _: Nothing) -> Answer<Vec<LinkKind>> {
        Ok(vec![self.kind.clone()])
    }

    async fn open(&self, _: &Call, asked: LinkAsked) -> Answer<Result<Linked, Problem>> {
        let links = self.links.lock().unwrap_or_else(PoisonError::into_inner);
        let found = links
            .get(asked.value.reveal())
            .filter(|_| asked.kind == self.kind);
        Ok(found
            .cloned()
            .ok_or_else(|| Problem::not_found(&self.refusal)))
    }
}
