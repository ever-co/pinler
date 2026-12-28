// SPDX-License-Identifier: Apache-2.0
//! What the server answers a browser beside the API: the files of the web app, its entry page at every address of the
//! app, and the pages of the modules.

mod boot;
mod door;
mod entry;
mod files;
mod key_session;
mod policy;
mod session;
mod workspace;

pub use boot::{Arrivals, BootSources, DemoRole, DemoTerms, Legal, Methods, NoArrivals, SignIn};
pub use door::FrontDoor;
pub use files::{AppFiles, NoApp};
pub use key_session::{DemoKey, KeySessions};
