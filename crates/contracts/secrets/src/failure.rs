// SPDX-License-Identifier: Apache-2.0
//! Why a secret could not be read.

/// The codes of a failed read.
pub mod codes {
    /// The store of the secrets cannot be reached now: a keychain that is locked, a service that does not answer.
    pub const STORE_UNAVAILABLE: &str = "secret_store_unavailable";
}
