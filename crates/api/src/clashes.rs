// SPDX-License-Identifier: Apache-2.0
//! Two modules that claim the same thing. The router would stop the whole program over one of these, without a word
//! about whose fault it is.

use std::collections::BTreeMap;

use ever_pinler_core::name::ModuleId;
use ever_pinler_http::{each_operation, policy_of};
use ever_pinler_plugin_api::tool::ToolPolicy;
use utoipa::openapi::{OpenApi, RefOr, Schema};

use crate::document::Described;

/// What is claimed already, and by which module.
#[derive(Default)]
struct Claims {
    claimed: BTreeMap<String, (ModuleId, String)>,
    problems: Vec<String>,
}

impl Claims {
    /// Claims `thing` in the words of `as_written`. The same words may come again where `again` allows it.
    fn claim(&mut self, module: &ModuleId, thing: String, as_written: &str, again: bool) {
        let Some((owner, written)) = self.claimed.get(&thing) else {
            let claim = (module.clone(), as_written.to_owned());
            self.claimed.insert(thing, claim);
            return;
        };
        if again && written == as_written {
            return;
        }
        self.problems.push(format!(
            "{module}: {as_written} is taken by {written} of {owner}"
        ));
    }
}

/// Every address, operation id and tool name that two operations claim.
pub(crate) fn clashes<'a>(modules: impl Iterator<Item = &'a Described> + Clone) -> Vec<String> {
    let mut claims = Claims::default();
    for routes in modules.clone() {
        let module = &routes.module;
        for (method, path, operation) in each_operation(&routes.document) {
            let shape = without_names(path);
            claims.claim(module, format!("path {shape}"), path, true);
            let call = format!("{method} {path}");
            claims.claim(module, format!("call {method} {shape}"), &call, false);
            let id = operation.operation_id.as_deref().unwrap_or_default();
            let operation_id = format!("the operation {id}");
            claims.claim(module, operation_id.clone(), &operation_id, false);
            if let Some(ToolPolicy::Tool(note)) = policy_of(operation).map(|policy| policy.tool) {
                let tool = format!("the tool {}", note.name);
                claims.claim(module, tool.clone(), &tool, false);
            }
        }
    }
    claims.problems.extend(different_schemas(modules));
    claims.problems
}

/// The document names a schema once, so two different ones cannot share a name.
fn different_schemas<'a>(modules: impl Iterator<Item = &'a Described>) -> Vec<String> {
    let mut known: BTreeMap<&str, (&ModuleId, &RefOr<Schema>)> = BTreeMap::new();
    let mut problems = Vec::new();
    for routes in modules {
        for (name, schema) in schemas(&routes.document) {
            let (owner, first) = known.entry(name).or_insert((&routes.module, schema));
            if *first != schema {
                let module = &routes.module;
                problems.push(format!(
                    "{module}: the schema {name} of {owner} is another one"
                ));
            }
        }
    }
    problems
}

fn schemas(document: &OpenApi) -> impl Iterator<Item = (&str, &RefOr<Schema>)> {
    let components = document.components.iter();
    let schemas = components.flat_map(|components| &components.schemas);
    schemas.map(|(name, schema)| (name.as_str(), schema))
}

/// `/v1/runs/{id}` and `/v1/runs/{run}` are one address, so the names of the values do not count.
fn without_names(path: &str) -> String {
    let segment = |part: &str| match part.strip_prefix('{') {
        Some(name) if name.starts_with('*') => "{*}".to_owned(),
        Some(_) => "{}".to_owned(),
        None => part.to_owned(),
    };
    let segments: Vec<String> = path.split('/').map(segment).collect();
    segments.join("/")
}
