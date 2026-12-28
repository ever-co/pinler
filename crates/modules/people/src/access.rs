// SPDX-License-Identifier: Apache-2.0
//! Who may see and change people, what a key for another program may do with them, and what the audit record keeps.

use ever_pinler_core::access::{PermissionDecl, ScopeDecl};
use ever_pinler_core::name::{AuditType, PermissionName, ScopeName};
use ever_pinler_core::principal::Role;
use ever_pinler_events::AuditDecl;

pub(crate) const SEE: PermissionName = PermissionName::from_static("people.see");
pub(crate) const CHANGE: PermissionName = PermissionName::from_static("people.change");
const EXPORT: PermissionName = PermissionName::from_static("people.export");
const FIND: PermissionName = PermissionName::from_static("people.find");
const ACROSS: PermissionName = PermissionName::from_static("people.across");

pub(crate) const READ_KEY: ScopeName = ScopeName::from_static("people.read");
pub(crate) const WRITE_KEY: ScopeName = ScopeName::from_static("people.write");
const EXPORT_KEY: ScopeName = ScopeName::from_static("people.export");
const FIND_KEY: ScopeName = ScopeName::from_static("people.find");
const ERASE_KEY: ScopeName = ScopeName::from_static("people.erase");

const ERASED: AuditType = AuditType::from_static("people.person.erased");
const HANDED_OVER: AuditType = AuditType::from_static("people.person.handed-over");
const EXPORTED: AuditType = AuditType::from_static("people.list.exported");
const REMOVED_MANY: AuditType = AuditType::from_static("people.list.removed");
const MERGED_BY_RULE: AuditType = AuditType::from_static("people.list.merged-by-rule");
const SETTINGS_CHANGED: AuditType = AuditType::from_static("people.settings.changed");

pub(crate) fn permissions() -> Vec<PermissionDecl> {
    let everybody = [Role::Viewer, Role::Editor, Role::Owner];
    let declared = |name: PermissionName, title: &str, roles: &[Role]| PermissionDecl {
        name,
        title: title.to_owned(),
        roles: roles.to_vec(),
    };
    vec![
        declared(SEE, "See the people of a project", &everybody),
        declared(
            CHANGE,
            "Add, change and remove people",
            &[Role::Editor, Role::Owner],
        ),
        declared(
            EXPORT,
            "Export people into a file",
            &[Role::Editor, Role::Owner],
        ),
        declared(
            FIND,
            "Look for people and companies with paid tools",
            &[Role::Editor, Role::Owner],
        ),
        declared(
            ACROSS,
            "See the people of every project together",
            &[Role::Owner],
        ),
    ]
}

/// None of the scopes every key has today shows a person: whoever makes a key says so.
pub(crate) fn scopes() -> Vec<ScopeDecl> {
    let declared = |name: ScopeName, title: &str, includes: &[ScopeName]| ScopeDecl {
        name,
        title: title.to_owned(),
        includes: includes.to_vec(),
    };
    vec![
        declared(READ_KEY, "Read people", &[]),
        declared(WRITE_KEY, "Add and change people", &[READ_KEY]),
        declared(EXPORT_KEY, "Export people", &[READ_KEY]),
        declared(FIND_KEY, "Look for people with paid tools", &[READ_KEY]),
        declared(ERASE_KEY, "Erase people for good", &[READ_KEY]),
    ]
}

/// Each entry holds the project and a number, never who the person was.
pub(crate) fn audit_entries() -> Vec<AuditDecl> {
    vec![
        AuditDecl::new(ERASED, "Erased a person"),
        AuditDecl::new(HANDED_OVER, "Handed a person what is known about them"),
        AuditDecl::new(EXPORTED, "Exported people"),
        AuditDecl::new(REMOVED_MANY, "Removed several people"),
        AuditDecl::new(MERGED_BY_RULE, "Merged people by the rule of the project"),
        AuditDecl::new(SETTINGS_CHANGED, "Changed how people are kept"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_viewer_sees_people_and_changes_none() {
        let of = |role: Role| -> Vec<String> {
            let held = permissions().into_iter();
            let held = held.filter(|one| one.roles.contains(&role));
            held.map(|one| one.name.to_string()).collect()
        };
        assert_eq!(of(Role::Viewer), ["people.see"]);
        assert_eq!(
            of(Role::Editor),
            [
                "people.see",
                "people.change",
                "people.export",
                "people.find"
            ]
        );
        assert_eq!(of(Role::Owner).len(), permissions().len());
    }

    /// The scopes of today are `read` and `research`. A key with one of them was made before there were people here.
    #[test]
    fn no_scope_of_another_module_opens_people() {
        for scope in scopes() {
            let of_people = |name: &ScopeName| name.as_str().starts_with("people.");
            assert!(of_people(&scope.name), "{}", scope.name);
            assert!(scope.includes.iter().all(of_people), "{}", scope.name);
        }
    }
}
