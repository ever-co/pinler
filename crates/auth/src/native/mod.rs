// SPDX-License-Identifier: Apache-2.0
//! The provider of the hosted and self-hosted server: keys from memory and from the module that stores them, sessions
//! from the module `identity`, and the workspace a person works in.

mod keys;
mod links;
mod provider;
mod sessions;
mod workspace;

pub use keys::{KeyBook, Keys, MissingWorkspace, is_integration_key};
pub use links::{KindTwice, LinkBook};
pub use provider::{InOwnWorkspace, NativeParts, NativeSignIn};
pub use sessions::SessionCheck;
pub use workspace::{WORKSPACE_HEADER, WorkspaceAsk, WorkspaceChoice, WorkspaceRefusal};
