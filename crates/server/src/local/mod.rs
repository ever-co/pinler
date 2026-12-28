// SPDX-License-Identifier: Apache-2.0
//! An installation for one person on their own computer.
//!
//! The server and the command `open` share a folder only this person can read. In it are a key and the address of the
//! server that runs. `open` asks that server for an address that lets one browser in. Neither shows the key to the
//! other: each proves that it has it, so a program of somebody else that took over the port learns nothing.

mod folder;
mod launch;
mod open;
mod proof;
mod rules;

pub use folder::{DataFolder, FolderError};
pub use open::{Invitation, NotOpened, invite, show};

pub(crate) use folder::RunningServer;
pub(crate) use launch::{Launches, PATH as LAUNCH, launches};
pub(crate) use rules::{from_this_computer, only_here};
