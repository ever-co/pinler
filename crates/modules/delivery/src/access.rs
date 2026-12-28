// SPDX-License-Identifier: Apache-2.0
//! What a key for another program may do with the mail of a project, and what the audit record keeps.

use ever_pinler_core::access::ScopeDecl;
use ever_pinler_core::name::{AuditType, ScopeName};
use ever_pinler_events::AuditDecl;

pub(crate) const READ_KEY: ScopeName = ScopeName::from_static("delivery.read");
pub(crate) const WRITE_KEY: ScopeName = ScopeName::from_static("delivery.write");

pub(crate) const LIFTED: AuditType = AuditType::from_static("delivery.entry.lifted");
pub(crate) const SEPARATED: AuditType = AuditType::from_static("delivery.clients.changed");
pub(crate) const SETTINGS_CHANGED: AuditType = AuditType::from_static("delivery.settings.changed");

/// None of the scopes every key has today shows an address: whoever makes a key says so. No scope lifts an entry.
pub(crate) fn scopes() -> Vec<ScopeDecl> {
    vec![
        ScopeDecl {
            name: READ_KEY,
            title: "Read who nobody writes to".to_owned(),
            includes: Vec::new(),
        },
        ScopeDecl {
            name: WRITE_KEY,
            title: "Put people on the list \"do not write\"".to_owned(),
            includes: vec![READ_KEY],
        },
    ]
}

/// Each entry holds the project and the id of the entry, never an address.
pub(crate) fn audit_entries() -> Vec<AuditDecl> {
    vec![
        AuditDecl::new(LIFTED, "Took an entry off the list \"do not write\""),
        AuditDecl::new(SEPARATED, "Said whether projects are separate clients"),
        AuditDecl::new(SETTINGS_CHANGED, "Changed how a project sends mail"),
    ]
}
