// SPDX-License-Identifier: Apache-2.0
//! What contradicts itself in a module.

use std::collections::BTreeSet;

use ever_pinler_core::name::{DeclName, PartId, PermissionName, ToolName};
use ever_pinler_db::TableDecl;
use ever_pinler_events::personal_data;
use ever_pinler_http::{ModuleRouter, OperationPolicy, policy_of};
use ever_pinler_jobs::HOST;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::PartKind;
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_receivers_api::{OutsideEventDecl, outside_problems};

use crate::context::ModuleContext;
use crate::declared::{declarations_of, said_by};
use crate::holds::HoldsDecl;
use crate::module::{Module, ServiceRegistrar};
use crate::personal::unsaid;
use crate::tools::tools_of;

/// Everything a module declares that does not fit together. The server starts with none of these, and the test of a
/// module asks for an empty list. No database is needed.
#[must_use]
pub fn module_problems(module: &dyn Module, platform: &Version) -> Vec<String> {
    let mut problems = module.manifest().problems(platform);
    problems.extend(identity(module));
    problems.extend(names(module));
    problems.extend(services(module));
    problems.extend(data(module));
    problems.extend(unsaid(module));
    let (_, document, routes) = ModuleRouter::<ModuleContext>::into_parts(module.router());
    problems.extend(routes);
    let policies: Vec<OperationPolicy> = document
        .paths
        .paths
        .into_values()
        .flat_map(|path| [path.get, path.put, path.post, path.delete, path.patch])
        .flatten()
        .filter_map(|operation| policy_of(&operation))
        .collect();
    problems.extend(access(module, &policies));
    problems.extend(turns(module));
    problems.extend(declared_names(module));
    problems.extend(declarations(module));
    problems.extend(outside(module));
    problems.extend(tools(module, &policies));
    problems.extend(tools_of(module).1);
    problems
}

fn identity(module: &dyn Module) -> Vec<String> {
    let id = module.id();
    let manifest = module.manifest();
    let mut problems = Vec::new();
    if id == HOST {
        problems.push(format!("the id {id} belongs to the server itself"));
    }
    if manifest.kind != PartKind::Module {
        problems.push("the manifest is one of a plugin".to_owned());
    }
    if manifest.id != PartId::from(id.clone()) {
        problems.push(format!(
            "the manifest names {}, the module is {id}",
            manifest.id
        ));
    }
    for event in module.events() {
        if event.event_type.module() != id.as_str() {
            problems.push(format!(
                "event {} starts with the id of another module",
                event.event_type
            ));
        }
        problems.extend(personal_data(&event));
    }
    problems
}

fn names(module: &dyn Module) -> Vec<String> {
    let jobs = module.jobs();
    let tasks = module.tasks();
    let consumers = module.consumers();
    let listeners = module.listeners();
    let events = module.events();
    let alerts = module.alerts();
    let entries = module.audit_entries();
    let handlers = module.tool_handlers();
    let mut problems = Vec::new();
    problems.extend(twice("job", jobs.iter().map(|one| one.kind.as_str())));
    problems.extend(twice("task", tasks.iter().map(|one| one.name.as_str())));
    // Both become jobs whose kind has this name.
    let listeners = listeners.iter().map(|one| one.name.as_str());
    let consumers = consumers.iter().map(|one| one.name.as_str());
    problems.extend(twice("consumer", consumers.chain(listeners)));
    problems.extend(twice(
        "event",
        events.iter().map(|one| one.event_type.as_str()),
    ));
    problems.extend(twice("alert", alerts.iter().map(|one| one.kind.as_str())));
    let turns = module.turns();
    problems.extend(twice(
        "turn",
        turns.iter().map(|one| one.form.kind.as_str()),
    ));
    problems.extend(twice(
        "audit entry",
        entries.iter().map(|one| one.entry_type.as_str()),
    ));
    problems.extend(twice(
        "tool handler",
        handlers.iter().map(|one| one.tool.as_str()),
    ));
    problems
}

fn twice<'a>(what: &str, names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    names
        .filter(|name| !seen.insert(*name))
        .map(|name| format!("{what} {name} is declared twice"))
        .collect()
}

fn services(module: &dyn Module) -> Vec<String> {
    let mut registrar = ServiceRegistrar::default();
    module.services(&mut registrar);
    let registered: BTreeSet<String> = registrar
        .into_registrations()
        .iter()
        .map(|registration| registration.contract.to_string())
        .collect();
    let manifest = module.manifest();
    let declared: BTreeSet<String> = manifest
        .provides
        .iter()
        .map(|provided| provided.contract.to_string())
        .collect();
    let missing = declared
        .difference(&registered)
        .map(|contract| format!("{contract} is in the manifest and not registered"));
    let extra = registered
        .difference(&declared)
        .map(|contract| format!("{contract} is registered and not in the manifest"));
    missing.chain(extra).collect()
}

fn data(module: &dyn Module) -> Vec<String> {
    let Some(migrations) = module.migrations() else {
        return Vec::new();
    };
    let mut problems = migrations.problems();
    let planned = module.data_plan().map(|plan| plan.tables());
    let planned: BTreeSet<_> = planned.unwrap_or_default().into_iter().collect();
    let tables = migrations.tables().iter();
    let tables = tables.filter(|table| table.holds_workspaces());
    let tables: BTreeSet<_> = tables.map(|table| table.name.clone()).collect();
    for table in tables.difference(&planned) {
        problems.push(format!(
            "table {table} holds data of workspaces and no data plan covers it"
        ));
    }
    let known: BTreeSet<_> = migrations
        .tables()
        .iter()
        .map(|table| table.name.clone())
        .collect();
    for table in planned.difference(&known) {
        problems.push(format!(
            "the data plan covers {table}, which no migration makes"
        ));
    }
    problems.extend(migrations.tables().iter().filter_map(names_a_person));
    problems
}

/// A table whose rows never change keeps them when a person is erased, so it may not say who they are. Only a table that
/// shows its columns can be asked.
fn names_a_person(table: &TableDecl) -> Option<String> {
    if !table.is_frozen() {
        return None;
    }
    let name = &table.name;
    let columns = table.column_names();
    if columns.is_empty() {
        return Some(format!(
            "the rows of {name} never change and it does not show its columns"
        ));
    }
    let person = columns.iter().find(|column| {
        let (_, column) = column.rsplit_once('.').unwrap_or_default();
        column == "contact" || column == "contact_id" || column.ends_with("_contact_id")
    })?;
    Some(format!(
        "the rows of {name} never change and {person} names a person, who can be erased"
    ))
}

fn access(module: &dyn Module, policies: &[OperationPolicy]) -> Vec<String> {
    let permissions = module.permissions();
    let known: BTreeSet<_> = permissions.iter().map(|one| one.name.clone()).collect();
    policies
        .iter()
        .filter_map(|policy| policy.access.permission.as_ref())
        .filter(|permission| !known.contains(*permission))
        .map(|permission| format!("a route needs the undeclared permission {permission}"))
        .collect()
}

fn turns(module: &dyn Module) -> Vec<String> {
    let id = module.id();
    let mut problems = Vec::new();
    for turn in module.turns() {
        problems.extend(turn.form.problems(&id));
        let what = format!("turn {}", turn.form.kind);
        problems.extend(undeclared(module, &what, &turn.form.permission));
    }
    problems
}

/// What a module runs alone, shows as cards, makes out of the records of others and uses of them.
fn declared_names(module: &dyn Module) -> Vec<String> {
    let (running, cards, uses) = (module.running(), module.cards(), module.uses());
    let mut problems = twice("running", running.iter().map(|one| one.name.as_str()));
    problems.extend(twice("card", cards.iter().map(|one| one.record.as_str())));
    problems.extend(twice("use", uses.iter().map(|one| one.name.as_str())));
    let holds: Vec<String> = module.holds().iter().map(HoldsDecl::name).collect();
    problems.extend(twice("hold", holds.iter().map(String::as_str)));
    for one in &running {
        problems.extend(foreign(module, "running", &one.name));
        if let Some(permission) = &one.access.permission {
            let what = format!("running {}", one.name);
            problems.extend(undeclared(module, &what, permission));
        }
    }
    for one in &uses {
        problems.extend(foreign(module, "use", &one.name));
        let what = format!("use {}", one.name);
        problems.extend(undeclared(module, &what, &one.permission));
        problems.extend(one.problems());
    }
    problems
}

/// What a module declares for the features of others.
fn declarations(module: &dyn Module) -> Vec<String> {
    let mut problems = Vec::new();
    let mut kinds = BTreeSet::new();
    let mut names = BTreeSet::new();
    for one in declarations_of(module) {
        let (kind, name) = (one.kind.to_string(), &one.name);
        problems.extend(foreign(module, &kind, name));
        if !names.insert((kind.clone(), name.clone())) {
            problems.push(format!("{kind} {name} is declared twice"));
        }
        let said = one.problems.iter();
        problems.extend(said.map(|problem| format!("{kind} {name}: {problem}")));
        kinds.insert(kind);
    }
    let manifest = module.manifest();
    let in_manifest: BTreeSet<String> = manifest.declares.iter().map(ToString::to_string).collect();
    let missing = in_manifest.difference(&kinds);
    problems.extend(missing.map(|kind| format!("{kind} is in the manifest and not declared")));
    let extra = kinds.difference(&in_manifest);
    problems.extend(extra.map(|kind| format!("{kind} is declared and not in the manifest")));
    problems
}

/// How the events of a module that may leave read outside.
fn outside(module: &dyn Module) -> Vec<String> {
    outside_problems(&module.events(), &said_by::<OutsideEventDecl>(module))
}

fn foreign(module: &dyn Module, what: &str, name: &DeclName) -> Option<String> {
    let is_own = name.module() == module.id().as_str();
    (!is_own).then(|| format!("{what} {name} starts with the id of another module"))
}

fn undeclared(module: &dyn Module, what: &str, permission: &PermissionName) -> Option<String> {
    let permissions = module.permissions();
    let is_known = permissions.iter().any(|one| one.name == *permission);
    (!is_known).then(|| format!("{what} needs the undeclared permission {permission}"))
}

fn tools(module: &dyn Module, policies: &[OperationPolicy]) -> Vec<String> {
    let mut with_handler: BTreeSet<ToolName> = BTreeSet::new();
    let mut names = Vec::new();
    for policy in policies {
        if let ToolPolicy::Tool(note) = &policy.tool {
            names.push(note.name.clone());
            if note.handler.is_some() {
                with_handler.insert(note.name.clone());
            }
        }
    }
    let handlers = module.tool_handlers();
    for handler in &handlers {
        if handler.alone.is_some() {
            names.push(handler.tool.clone());
            with_handler.insert(handler.tool.clone());
        }
    }
    let mut problems = twice("tool", names.iter().map(ToolName::as_str));
    let declared: BTreeSet<ToolName> = handlers.iter().map(|one| one.tool.clone()).collect();
    for tool in with_handler.difference(&declared) {
        problems.push(format!(
            "the note of {tool} names a handler that is not declared"
        ));
    }
    for tool in declared.difference(&with_handler) {
        problems.push(format!("no tool note asks for the handler of {tool}"));
    }
    problems
}
