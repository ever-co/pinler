// SPDX-License-Identifier: Apache-2.0
//! Why a stored file could not be read or kept.

/// The codes of a failed call.
pub mod codes {
    /// The place of the files is not set up: no folder named, no store reachable with the settings.
    pub const NOT_SET_UP: &str = "storage_not_set_up";
    /// The place could not be read or written now. Another try may work.
    pub const UNAVAILABLE: &str = "storage_unavailable";
}
