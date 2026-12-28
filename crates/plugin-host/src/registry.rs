// SPDX-License-Identifier: Apache-2.0
//! The registry of modules and plugins. One place fills it, at the start of the program, and nothing is added later.

use std::collections::BTreeSet;
use std::sync::Arc;

use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::{ModuleId, PartId, RecordKind};
use ever_pinler_module_api::{
    AlertKinds, DeclaredKind, DeclaredTurn, Module, TurnKinds, module_problems, said_by,
};
use ever_pinler_plugin_api::manifest::{Layer, Manifest};
use ever_pinler_plugin_api::plugin::{Plugin, registration_problems};
use ever_pinler_plugin_api::{Capability, Version};
use ever_pinler_receivers_api::{OutsideEventDecl, shared_names};

use crate::mail_ways::mail_problem;

/// What a plugin may do of all it asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Grant {
    /// All of it: the plugin is part of this build, and whoever built it read its manifest.
    Everything,
    /// These and no others.
    Only(Vec<Capability>),
}

/// A plugin with what it may do.
#[derive(Clone)]
pub struct RegisteredPlugin {
    /// The plugin.
    pub plugin: Arc<dyn Plugin>,
    /// What it may do.
    pub grant: Grant,
}

impl std::fmt::Debug for RegisteredPlugin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "RegisteredPlugin({})", self.plugin.manifest().id)
    }
}

/// Every module and plugin of a build.
#[derive(Clone, Default)]
pub struct Registry {
    modules: Vec<Arc<dyn Module>>,
    plugins: Vec<RegisteredPlugin>,
}

impl Registry {
    /// Adds a module.
    #[must_use]
    pub fn module(mut self, module: impl Module) -> Self {
        self.modules.push(Arc::new(module));
        self
    }

    /// Adds a plugin of this build.
    #[must_use]
    pub fn plugin(self, plugin: impl Plugin + 'static) -> Self {
        self.granted(Arc::new(plugin), Grant::Everything)
    }

    /// Adds a plugin an operator installed, with what the operator allowed.
    #[must_use]
    pub fn operator_plugin(self, plugin: Arc<dyn Plugin>, allowed: Vec<Capability>) -> Self {
        self.granted(plugin, Grant::Only(allowed))
    }

    /// Leaves out the part with this id, so that a test can put one of its own in its place.
    #[must_use]
    pub fn without(mut self, id: &str) -> Self {
        let other = |manifest: Manifest| manifest.id.to_string() != id;
        self.modules.retain(|module| other(module.manifest()));
        self.plugins.retain(|entry| other(entry.plugin.manifest()));
        self
    }

    fn granted(mut self, plugin: Arc<dyn Plugin>, grant: Grant) -> Self {
        self.plugins.push(RegisteredPlugin { plugin, grant });
        self
    }

    /// The modules, in the order they were added.
    #[must_use]
    pub fn modules(&self) -> &[Arc<dyn Module>] {
        &self.modules
    }

    /// The plugins, in the order they were added.
    #[must_use]
    pub fn plugins(&self) -> &[RegisteredPlugin] {
        &self.plugins
    }

    /// The manifests of all of them, modules first.
    #[must_use]
    pub fn manifests(&self) -> Vec<Manifest> {
        let modules = self.modules.iter().map(|module| module.manifest());
        let plugins = self.plugins.iter().map(|entry| entry.plugin.manifest());
        modules.chain(plugins).collect()
    }

    /// The kinds of alert the modules declare, in the order of the modules and, within one, as it declares them. The
    /// module of alerts is given them when it is added, so it is added after every module that raises one.
    #[must_use]
    pub fn alert_kinds(&self) -> AlertKinds {
        let declared = self.modules.iter().flat_map(|module| {
            let id = module.id();
            let kinds = module.alerts().into_iter();
            kinds.map(move |decl| DeclaredKind {
                module: id.clone(),
                decl,
            })
        });
        AlertKinds::new(declared.collect())
    }

    /// Everything of one kind that the modules declare, in the order of the modules and, within one, as it declares them. A
    /// module that has to know all of them at the start is given them when it is added.
    #[must_use]
    pub fn said<D: Declaration>(&self) -> Vec<(ModuleId, D)> {
        let said = self.modules.iter().flat_map(|module| {
            let id = module.id();
            let all = said_by::<D>(module.as_ref()).into_iter();
            all.map(move |what| (id.clone(), what))
        });
        said.collect()
    }

    /// The kinds of row the modules may open in "Your turn", in the same order. The module of that list is given them when it
    /// is added, so it is added after every module that opens one.
    #[must_use]
    pub fn turn_kinds(&self) -> TurnKinds {
        let declared = self.modules.iter().flat_map(|module| {
            let id = module.id();
            let kinds = module.turns().into_iter();
            kinds.map(move |decl| DeclaredTurn {
                module: id.clone(),
                decl,
            })
        });
        TurnKinds::new(declared.collect())
    }

    /// How every event that may leave this build reads outside, in the order of the modules.
    #[must_use]
    pub fn outside_events(&self) -> Vec<OutsideEventDecl> {
        let modules = self.modules.iter();
        let said = modules.map(|module| said_by::<OutsideEventDecl>(module.as_ref()));
        said.flatten().collect()
    }

    /// Each use of a kind of record that its module shows to nobody, and each look for who uses such a kind. A module that is
    /// not in this build has no records.
    fn uses_of_nothing(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for module in &self.modules {
            let id = module.id();
            for one in module.uses() {
                if self.shows(&one.from_module, &one.from) != Some(false) {
                    continue;
                }
                let (from, owner, name) = (&one.from, &one.from_module, &one.name);
                problems.push(format!(
                    "{id}: use {name} takes a {from}, and {owner} declares no card of it"
                ));
            }
            for one in module.holds() {
                if self.shows(&one.of_module, &one.of) != Some(false) {
                    continue;
                }
                let (of, owner, record) = (&one.of, &one.of_module, &one.record);
                problems.push(format!(
                    "{id}: a {record} holds a {of}, and {owner} declares no card of it"
                ));
            }
        }
        problems
    }

    /// Whether a module of this build shows this kind of record as cards.
    fn shows(&self, module: &ModuleId, kind: &RecordKind) -> Option<bool> {
        let mut modules = self.modules.iter();
        let module = modules.find(|one| one.id() == *module)?;
        Some(module.cards().iter().any(|card| card.record == *kind))
    }

    /// Everything in the parts themselves that keeps the server from starting, each with the part it is about.
    #[must_use]
    pub fn problems(&self, platform: &Version) -> Vec<String> {
        let mut problems = Vec::new();
        for module in &self.modules {
            let found = module_problems(module.as_ref(), platform);
            problems.extend(named(module.id(), found));
        }
        for entry in &self.plugins {
            let manifest = entry.plugin.manifest();
            let mut found = manifest.problems(platform);
            found.extend(registration_problems(entry.plugin.as_ref()));
            found.extend(grant_problem(&manifest, &entry.grant));
            found.extend(connection_problem(&entry.grant));
            found.extend(mail_problem(&manifest));
            problems.extend(named(manifest.id, found));
        }
        problems.extend(self.repeated_ids());
        problems.extend(self.alert_kinds().problems());
        problems.extend(self.turn_kinds().problems());
        problems.extend(self.uses_of_nothing());
        problems.extend(shared_names(&self.outside_events()));
        problems
    }

    fn repeated_ids(&self) -> Vec<String> {
        let mut seen: BTreeSet<PartId> = BTreeSet::new();
        let ids = self.manifests().into_iter().map(|manifest| manifest.id);
        ids.filter(|id| !seen.insert(id.clone()))
            .map(|id| format!("{id}: two parts have this id"))
            .collect()
    }
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ids = self.manifests().into_iter().map(|manifest| manifest.id);
        formatter.debug_list().entries(ids).finish()
    }
}

fn grant_problem(manifest: &Manifest, grant: &Grant) -> Option<String> {
    let is_from_outside = manifest.layer != Layer::Compiled;
    let has_everything = *grant == Grant::Everything;
    (is_from_outside && has_everything)
        .then(|| "it is no part of this build, so an operator has to say what it may do".to_owned())
}

/// A plugin of the build was read by whoever built it. What another one carries over a connection of its own, nobody can
/// see, so no operator can allow it.
fn connection_problem(grant: &Grant) -> Option<String> {
    let Grant::Only(allowed) = grant else {
        return None;
    };
    let is_connection = |one: &Capability| matches!(one, Capability::Tcp(_));
    allowed.iter().any(is_connection).then(|| {
        "`net.tcp` is only for plugins of the build, so an operator cannot allow it".to_owned()
    })
}

fn named(id: impl Into<PartId>, problems: Vec<String>) -> impl Iterator<Item = String> {
    let id = id.into();
    problems
        .into_iter()
        .map(move |problem| format!("{id}: {problem}"))
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract;
    use ever_pinler_core::contract::Nothing;
    use ever_pinler_core::name::{ModuleId, PluginId};
    use ever_pinler_plugin_api::plugin::Registrar;
    use ever_pinler_plugin_api::{HostRule, TcpRule};

    use super::*;

    const VERSION: Version = Version::new(0, 1, 0);

    contract! {
        /// Does nothing.
        trait Idle = "example.idle" @ 1, Contribution {
            /// Does nothing once.
            fn idle(Nothing) -> Nothing as "idle", resend Safe;
        }
    }

    struct Notes(&'static str);

    impl Module for Notes {
        fn id(&self) -> ModuleId {
            ModuleId::from_static("notes")
        }

        fn manifest(&self) -> Manifest {
            let id = ModuleId::parse(self.0).expect("an id");
            Manifest::module(id, "Notes", "Keeps notes.", VERSION)
        }
    }

    struct Forgetful;

    impl Plugin for Forgetful {
        fn manifest(&self) -> Manifest {
            let id = PluginId::from_static("example.forgetful");
            Manifest::plugin(id, "Forgetful", "Registers nothing.", VERSION).provides::<dyn Idle>()
        }

        fn register(&self, _: &mut Registrar) {}
    }

    struct Visitor;

    impl Plugin for Visitor {
        fn manifest(&self) -> Manifest {
            let id = PluginId::from_static("example.visitor");
            let mut manifest = Manifest::plugin(id, "Visitor", "Comes from outside.", VERSION);
            manifest.layer = Layer::Endpoint;
            manifest
        }

        fn register(&self, _: &mut Registrar) {}
    }

    #[test]
    fn a_part_left_out_makes_room_for_another_with_its_id() {
        let registry = Registry::default()
            .module(Notes("notes"))
            .plugin(Forgetful)
            .operator_plugin(Arc::new(Visitor), Vec::new())
            .without("notes")
            .without("example.forgetful")
            .module(Notes("notes"));
        let ids = registry
            .manifests()
            .into_iter()
            .map(|manifest| manifest.id.to_string());
        assert_eq!(ids.collect::<Vec<_>>(), ["notes", "example.visitor"]);
        assert_eq!(registry.problems(&VERSION), Vec::<String>::new());
    }

    #[test]
    fn no_operator_can_allow_a_connection_that_is_no_http() {
        let connections = Capability::Tcp(vec![TcpRule {
            host: HostRule::Named("smtp.example.com".into()),
            ports: vec![587],
        }]);
        let registry = Registry::default().operator_plugin(Arc::new(Visitor), vec![connections]);
        let problem = "example.visitor: `net.tcp` is only for plugins of the build, so an operator cannot allow it";
        assert_eq!(registry.problems(&VERSION), [problem]);
    }

    /// A plugin from outside that calls these hosts.
    struct Caller(HostRule);

    impl Plugin for Caller {
        fn manifest(&self) -> Manifest {
            Visitor
                .manifest()
                .capability(Capability::Http(vec![self.0.clone()]))
        }

        fn register(&self, _: &mut Registrar) {}
    }

    #[test]
    fn a_plugin_from_outside_that_calls_a_mail_service_does_not_start() {
        let problems = |rule: HostRule| {
            let registry = Registry::default().operator_plugin(Arc::new(Caller(rule)), Vec::new());
            registry.problems(&VERSION)
        };
        for rule in [
            HostRule::Named("API.Resend.com".into()),
            HostRule::Below("resend.com".into()),
        ] {
            let problems = problems(rule);
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(problems[0].starts_with("example.visitor: it calls "));
            assert!(problems[0].contains("Only `delivery` sends mail to a person."));
        }
        let elsewhere = problems(HostRule::Named("resend.com".into()));
        assert_eq!(elsewhere, Vec::<String>::new());
    }

    #[test]
    fn a_sound_build_has_no_problem() {
        let registry = Registry::default()
            .module(Notes("notes"))
            .operator_plugin(Arc::new(Visitor), Vec::new());
        assert_eq!(registry.problems(&VERSION), Vec::<String>::new());
    }

    #[test]
    fn every_problem_names_its_part() {
        let registry = Registry::default()
            .module(Notes("notes"))
            .module(Notes("other"))
            .module(Notes("notes"))
            .plugin(Forgetful)
            .plugin(Visitor);
        let problems = registry.problems(&VERSION);
        let expected = [
            "notes: the manifest names other, the module is notes",
            "example.forgetful: example.idle@1 is in the manifest and not registered",
            "example.visitor: it is no part of this build, so an operator has to say what it may do",
            "notes: two parts have this id",
        ];
        assert_eq!(problems, expected);
    }
}
