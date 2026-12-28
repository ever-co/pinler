// SPDX-License-Identifier: Apache-2.0
//! A data file that is not taken.

/// Why a data file is not taken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Unread(pub(crate) String);

pub(crate) fn yaml<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, Unread> {
    serde_saphyr::from_str(text).map_err(|why| Unread(why.to_string()))
}
