// SPDX-License-Identifier: Apache-2.0
//! Sealing of credentials. A sealed value opens only for the workspace and the use it was sealed for, so a row that is
//! copied to another workspace or read for another purpose opens nothing.

mod master_key;
mod token;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::secret::Secret;

pub use master_key::MasterKeyVault;
pub use token::{fingerprint, new_token, old_fingerprint};

/// What a value is sealed for. Both parts are inside the seal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedFor {
    /// The workspace. None for a value of the installation.
    pub workspace: Option<WorkspaceId>,
    /// The use, for example `connections.account`. It names a module and never changes, or old values stay shut.
    pub purpose: &'static str,
}

impl SealedFor {
    /// For this use in a workspace.
    #[must_use]
    pub const fn workspace(workspace: WorkspaceId, purpose: &'static str) -> Self {
        Self {
            workspace: Some(workspace),
            purpose,
        }
    }

    /// For this use of the installation.
    #[must_use]
    pub const fn installation(purpose: &'static str) -> Self {
        Self {
            workspace: None,
            purpose,
        }
    }
}

/// A sealed value as a column holds it.
#[derive(Clone, PartialEq, Eq)]
pub struct Sealed(pub Vec<u8>);

impl std::fmt::Debug for Sealed {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Sealed({} bytes)", self.0.len())
    }
}

/// Why a value was not sealed or not opened. It never says which part was wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum VaultError {
    /// The operator set no key.
    #[error("this installation has no key to seal with")]
    NoKey,
    /// The value was not sealed with this key, for this workspace and this use.
    #[error("the sealed value does not open")]
    DoesNotOpen,
    /// Sealing failed.
    #[error("the value could not be sealed")]
    NotSealed,
    /// The operating system gave no random bytes.
    #[error("the system has no random bytes")]
    NoRandomness,
}

/// Seals and opens values.
pub trait Vault: Send + Sync {
    /// Seals a value.
    fn seal(&self, sealed_for: &SealedFor, value: &Secret) -> Result<Sealed, VaultError>;

    /// Opens a value.
    fn open(&self, sealed_for: &SealedFor, value: &Sealed) -> Result<Secret, VaultError>;

    /// Seals an opened value for another workspace, when a row moves there.
    fn reseal(
        &self,
        value: &Sealed,
        from: &SealedFor,
        to: &SealedFor,
    ) -> Result<Sealed, VaultError> {
        let opened = self.open(from, value)?;
        self.seal(to, &opened)
    }

    /// Whether the key before the current one sealed it, so it has to be sealed again before the operator throws that key
    /// away. [`reseal`](Self::reseal) for the same use does it.
    fn is_sealed_with_the_key_before(&self, sealed_for: &SealedFor, value: &Sealed) -> bool {
        let _ = (sealed_for, value);
        false
    }
}
