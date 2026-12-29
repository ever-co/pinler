// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `identity`, and never read from its tables: who a session belongs to, who somebody
//! is, whose account a browser is signed in to, and whether a visitor may start one more thing.
//!
//! With the feature `testing` there is a fake in memory and the suite that the fake and the module both pass.

mod accounts;
mod people;
mod sessions;
mod sign_in;
#[cfg(feature = "testing")]
pub mod testing;
mod visitors;

pub use accounts::{
    Accounts, BrowserCookies, MOST_BODY_BYTES, SECURE_PREFIX, SESSION_COOKIE, body_too_long,
    foreign_origin, no_verified_account, session_is_old, sign_in_is_off, unreadable_body,
};
pub use people::{MAX_IDS, People, PersonCard, PersonKind, WorkspaceOwner, check_count};
pub use sessions::{EndedKeySession, FRESH_FOR, Session, SessionDigest, Sessions};
pub use sign_in::{DemoOffer, DemoRoleOffer, SignIn, SignInMethods, SignInOffer};
pub use visitors::{RunPlace, VisitorLimit, Visitors, visitor_workspace};
