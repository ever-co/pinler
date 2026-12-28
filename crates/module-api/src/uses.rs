// SPDX-License-Identifier: Apache-2.0
//! "Use this": what a module makes out of a record of another one, such as a campaign from a group of people.

use ever_pinler_core::name::{AreaId, DeclName, ModuleId, PermissionName, RecordKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::scope::TenantScope;

use crate::context::ModuleContext;
use crate::directory::Unavailable;

/// The place in an address where the record stands that is used.
const FROM: &str = "{from}";

/// One entry of the menu "Use this" at a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseDecl {
    /// Its name, which starts with the id of the module that makes the new record.
    pub name: DeclName,
    /// The module of the record that is used. The entry is left out where that module is not in the build.
    pub from_module: ModuleId,
    /// The kind of that record.
    pub from: RecordKind,
    /// The kind of record it makes. The new one keeps the record it came from.
    pub makes: RecordKind,
    /// What a person reads, such as "Write to these people".
    pub button: String,
    /// The page where the new one begins, below the address of the project. `{from}` stands for the record, which that
    /// page reads with [`RecordRef::read`].
    pub address: String,
    /// The permission of somebody who may make one.
    pub permission: PermissionName,
    /// The area of the menu the new one belongs to. The entry is not shown while that part is off.
    pub area: AreaId,
}

impl UseDecl {
    /// The page where a new one begins that is made from this record.
    #[must_use]
    pub fn address_of(&self, from: &RecordRef) -> String {
        self.address.replace(FROM, &from.to_string())
    }

    /// Whether it takes this record.
    #[must_use]
    pub fn takes(&self, record: &RecordRef) -> bool {
        self.from_module == record.module && self.from == record.kind
    }

    /// What does not fit together in it, for the start to refuse.
    pub(crate) fn problems(&self) -> Option<String> {
        let is_page = self.address.starts_with('/') && self.address.contains(FROM);
        let name = &self.name;
        (!is_page).then(|| format!("use {name} has an address without a page or without {FROM}"))
    }
}

impl ModuleContext {
    /// What can be made out of the records of other modules in this workspace: the entries whose own module and whose module
    /// of the used record are both on.
    pub async fn uses(&self, scope: &TenantScope) -> Result<Vec<UseDecl>, Unavailable> {
        let mut neighbours = self.neighbours(scope).await?;
        neighbours.retain(|one| one.on);
        let on: Vec<ModuleId> = neighbours.iter().map(|one| one.module.id()).collect();
        let uses = neighbours.iter().flat_map(|one| one.module.uses());
        Ok(uses.filter(|one| on.contains(&one.from_module)).collect())
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[test]
    fn a_new_record_begins_with_the_one_it_is_made_from() {
        let letter = UseDecl {
            name: DeclName::from_static("letters.from-note"),
            from_module: ModuleId::from_static("notes"),
            from: RecordKind::from_static("note"),
            makes: RecordKind::from_static("letter"),
            button: "Write a letter".to_owned(),
            address: "/letters/new?from={from}".to_owned(),
            permission: PermissionName::from_static("letters.write"),
            area: AreaId::from_static("letters"),
        };
        let kind = RecordKind::from_static("note");
        let note = RecordRef::new(ModuleId::from_static("notes"), kind, Uuid::from_u128(7));
        assert!(letter.takes(&note));
        let page = letter.address_of(&note);
        let (_, from) = page.split_once("from=").expect("the record");
        assert_eq!(RecordRef::read(from), Some(note));
        assert_eq!(letter.problems(), None);
        let nowhere = UseDecl {
            address: "/letters/new".to_owned(),
            ..letter
        };
        let expected = "use letters.from-note has an address without a page or without {from}";
        assert_eq!(nowhere.problems().as_deref(), Some(expected));
    }
}
