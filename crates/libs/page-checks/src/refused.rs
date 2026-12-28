// SPDX-License-Identifier: Apache-2.0
//! Why a check has no answer, for the person who asked.

use std::borrow::Cow;

use ever_pinler_page_reader::Failure;

/// A check without an answer. Its text is for the person who asked.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Refused(Cow<'static, str>);

impl Refused {
    pub(crate) fn new(sentence: impl Into<Cow<'static, str>>) -> Self {
        Self(sentence.into())
    }
}

impl From<Failure> for Refused {
    fn from(failure: Failure) -> Self {
        Self(failure.sentence())
    }
}
