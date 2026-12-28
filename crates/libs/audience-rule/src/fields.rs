// SPDX-License-Identifier: Apache-2.0
//! The fields a rule can ask.

use std::collections::BTreeMap;

use ever_pinler_core::name::DeclName;
#[cfg(feature = "testing")]
use ever_pinler_core::name::ModuleId;
use ever_pinler_people_api::{OwnField, OwnFields, PersonField};

/// The fields a project can ask: those the parts declare, and its own ones.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Fields {
    known: BTreeMap<DeclName, Declared>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Declared {
    field: PersonField,
    is_off: bool,
    /// How to ask it, for a field that a module answers for itself.
    own: Option<Own>,
}

/// How a field is asked that a module answers for itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Own {
    /// The declaration that answers it.
    pub(crate) by: DeclName,
    /// The field, with the tests it knows.
    pub(crate) field: OwnField,
}

impl Fields {
    /// These fields.
    #[must_use]
    pub fn new(fields: impl IntoIterator<Item = PersonField>) -> Self {
        Self::default().with(fields, false)
    }

    /// With the fields of parts that are switched off. A rule that asks one is refused by its name.
    #[must_use]
    pub fn and_off(self, fields: impl IntoIterator<Item = PersonField>) -> Self {
        self.with(fields, true)
    }

    /// With the fields a module answers for itself, whether it is on or off.
    #[must_use]
    pub fn and_own(mut self, said: &OwnFields, is_on: bool) -> Self {
        for field in &said.fields {
            let own = Own {
                by: said.name.clone(),
                field: field.clone(),
            };
            let declared = Declared {
                field: field.field.clone(),
                is_off: !is_on,
                own: Some(own),
            };
            self.known.insert(field.field.name.clone(), declared);
        }
        self
    }

    fn with(mut self, fields: impl IntoIterator<Item = PersonField>, is_off: bool) -> Self {
        for field in fields {
            let name = field.name.clone();
            let own = None;
            self.known.insert(name, Declared { field, is_off, own });
        }
        self
    }

    /// The field with this name, also when its part is off.
    #[must_use]
    pub fn named(&self, name: &DeclName) -> Option<&PersonField> {
        self.known.get(name).map(|declared| &declared.field)
    }

    /// The same with the fields of one more part switched off.
    #[cfg(feature = "testing")]
    pub(crate) fn without(mut self, module: &ModuleId) -> Self {
        for (name, declared) in &mut self.known {
            declared.is_off |= name.module() == module.as_str();
        }
        self
    }

    /// How to ask a field that a module answers for itself. None for every other one.
    pub(crate) fn own(&self, name: &DeclName) -> Option<&Own> {
        self.known.get(name)?.own.as_ref()
    }

    pub(crate) fn is_off(&self, name: &DeclName) -> bool {
        self.known.get(name).is_some_and(|declared| declared.is_off)
    }
}
