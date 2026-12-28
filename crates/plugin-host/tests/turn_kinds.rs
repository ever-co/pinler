// SPDX-License-Identifier: Apache-2.0
//! The kinds of row in "Your turn" come from the modules that open them, and two modules that declare one kind keep the
//! server from starting.

use ever_pinler_core::access::PermissionDecl;
use ever_pinler_core::async_trait;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Role;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::ApiResult;
use ever_pinler_module_api::{Module, ModuleContext, OpenPage, OpenRecords, TurnDecl};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_host::Registry;
use ever_pinler_turns_api::OpenTurn;
use ever_pinler_turns_api::testing::{ADVICE, DECIDE, NEEDS_ANSWER, forms};

const VERSION: Version = Version::new(0, 1, 0);

struct NothingWaits;

#[async_trait]
impl OpenRecords for NothingWaits {
    async fn page(
        &self,
        _: &ModuleContext,
        _: &TenantTxn,
        _: &OpenPage,
    ) -> ApiResult<Vec<OpenTurn>> {
        Ok(Vec::new())
    }
}

/// A module that only declares the kinds of `notes`, under this id.
struct Notes(&'static str);

impl Module for Notes {
    fn id(&self) -> ModuleId {
        ModuleId::from_static(self.0)
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(self.id(), self.0, "Keeps notes.", VERSION)
    }

    fn permissions(&self) -> Vec<PermissionDecl> {
        vec![PermissionDecl {
            name: DECIDE,
            title: "Decide about notes".to_owned(),
            roles: vec![Role::Owner],
        }]
    }

    fn turns(&self) -> Vec<TurnDecl> {
        let forms = forms().into_iter();
        forms
            .map(|form| TurnDecl::new(form, NothingWaits))
            .collect()
    }
}

#[test]
fn a_build_knows_the_kinds_of_its_modules() {
    let registry = Registry::default().module(Notes("notes"));
    assert_eq!(registry.problems(&VERSION), Vec::<String>::new());
    let kinds = registry.turn_kinds();
    let names: Vec<&str> = kinds
        .all()
        .iter()
        .map(|one| one.decl.form.kind.as_str())
        .collect();
    let expected = [
        "notes.needs-answer",
        "notes.due",
        "notes.stopped",
        "notes.to-do",
        "notes.advice",
    ];
    assert_eq!(names, expected, "as the module declares them");
    let advice = kinds.named(&ADVICE).map(|one| one.module.as_str());
    assert_eq!(advice, Some("notes"));
}

#[test]
fn two_modules_that_declare_one_kind_keep_the_server_from_starting() {
    let registry = Registry::default()
        .module(Notes("notes"))
        .module(Notes("letters"));
    let problems = registry.problems(&VERSION);
    let twice = format!("turn {NEEDS_ANSWER} is declared by both notes and letters");
    assert!(problems.contains(&twice), "{problems:?}");
    let foreign = format!("letters: turn {NEEDS_ANSWER} starts with the id of another module");
    assert!(problems.contains(&foreign), "{problems:?}");
}
