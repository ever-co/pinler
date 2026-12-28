// SPDX-License-Identifier: Apache-2.0
//! What a role needs to read, change and approve texts.

use ever_pinler_core::access::PermissionDecl;
use ever_pinler_core::name::PermissionName;
use ever_pinler_core::principal::Role;

pub(crate) const READ: PermissionName = PermissionName::from_static("templates.read");
pub(crate) const EDIT: PermissionName = PermissionName::from_static("templates.edit");
pub(crate) const APPROVE: PermissionName = PermissionName::from_static("templates.approve");
/// The confirmation and the welcome of an audience. Everybody who signs up gets them, without anybody pressing "Send".
pub(crate) const APPROVE_AUDIENCE: PermissionName =
    PermissionName::from_static("templates.approve-audience");

pub(crate) fn permissions() -> Vec<PermissionDecl> {
    let declared = |name, title: &str, roles: &[Role]| PermissionDecl {
        name,
        title: title.to_owned(),
        roles: roles.to_vec(),
    };
    vec![
        declared(
            READ,
            "Read texts",
            &[Role::Viewer, Role::Editor, Role::Owner],
        ),
        declared(EDIT, "Write texts", &[Role::Editor, Role::Owner]),
        declared(APPROVE, "Approve texts", &[Role::Editor, Role::Owner]),
        declared(
            APPROVE_AUDIENCE,
            "Approve the texts everybody gets who joins an audience",
            &[Role::Owner],
        ),
    ]
}
