// SPDX-License-Identifier: Apache-2.0
//! The operations of a running server: what the guard looks up before a handler runs.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use axum::http::Method;
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::problem::{FieldProblem, Problem};
use utoipa::openapi::path::ParameterIn;
use utoipa::openapi::{OpenApi, RefOr, path};

use crate::answer::ApiResult;
use crate::policy::OperationPolicy;
use crate::router::{each_operation, policy_of};

/// An operation and whose it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    /// Its id in the API document.
    pub id: String,
    /// The module that answers it. Absent for the few of the server itself.
    pub module: Option<ModuleId>,
    /// Its method.
    pub method: Method,
    /// Its path, with the names of its values in braces.
    pub path: String,
    /// What it declares about itself.
    pub policy: OperationPolicy,
    /// The names it reads from the query.
    pub query: BTreeSet<String>,
}

/// Where the operations of sign-in stand.
const SIGN_IN: &str = "/api/auth/";

impl Operation {
    /// Whether it is one of sign-in, which reads the cookies of a browser and checks its page by itself.
    #[must_use]
    pub fn is_of_sign_in(&self) -> bool {
        self.path.starts_with(SIGN_IN) && self.policy.access.credential == CredentialNeed::None
    }

    /// Refuses a query with a name the operation does not know, because somebody who misspells a filter must not get the
    /// whole list. An operation that reads no query takes any, as a client may add one to get past a cache.
    pub fn check_query(&self, query: Option<&str>) -> ApiResult<()> {
        if self.query.is_empty() {
            return Ok(());
        }
        let mut problems = Vec::new();
        for (name, _) in url::form_urlencoded::parse(query.unwrap_or_default().as_bytes()) {
            if !self.query.contains(name.as_ref()) {
                problems.push(FieldProblem {
                    message: format!("property {name} should not exist"),
                    path: name.into_owned(),
                });
            }
        }
        if problems.is_empty() {
            return Ok(());
        }
        let sentences: Vec<&str> = problems.iter().map(|one| one.message.as_str()).collect();
        Err(Problem::invalid(sentences.join(", "), problems).into())
    }
}

fn query_names(operation: &path::Operation) -> BTreeSet<String> {
    let parameters = operation.parameters.iter().flatten();
    parameters
        .filter_map(|parameter| match parameter {
            RefOr::T(parameter) => Some(parameter),
            RefOr::Ref(_) => None,
        })
        .filter(|parameter| matches!(parameter.parameter_in, ParameterIn::Query))
        .map(|parameter| parameter.name.clone())
        .collect()
}

/// The operations of one part of the server, by their path.
#[derive(Debug, Clone, Default)]
pub struct Operations {
    by_path: HashMap<String, Vec<Arc<Operation>>>,
}

impl Operations {
    /// Every operation of a document that carries a policy.
    #[must_use]
    pub fn of(document: &OpenApi, module: Option<&ModuleId>) -> Self {
        let mut by_path: HashMap<String, Vec<Arc<Operation>>> = HashMap::new();
        for (method, path, operation) in each_operation(document) {
            let Some(policy) = policy_of(operation) else {
                continue;
            };
            let operation = Operation {
                id: operation.operation_id.clone().unwrap_or_default(),
                module: module.cloned(),
                method,
                path: path.to_owned(),
                policy,
                query: query_names(operation),
            };
            by_path
                .entry(path.to_owned())
                .or_default()
                .push(Arc::new(operation));
        }
        Self { by_path }
    }

    /// The operation that answers this method at this path. A read that asks for the headers alone is the read.
    #[must_use]
    pub fn find(&self, method: &Method, path: &str) -> Option<&Arc<Operation>> {
        let method = read_for_head(method);
        self.at(path).iter().find(|one| one.method == *method)
    }

    /// Whether an operation answers this method at the path of a request, `/v1/runs/7` for `/v1/runs/{id}`.
    #[must_use]
    pub fn answers(&self, method: &Method, requested: &str) -> bool {
        let method = read_for_head(method);
        self.fitting(requested).any(|one| one.method == *method)
    }

    /// Every operation whose path the path of a request fits, whatever its method.
    pub fn fitting<'a>(&'a self, requested: &'a str) -> impl Iterator<Item = &'a Arc<Operation>> {
        self.iter().filter(move |one| fits(&one.path, requested))
    }

    /// Every operation at this path.
    #[must_use]
    pub fn at(&self, path: &str) -> &[Arc<Operation>] {
        self.by_path.get(path).map_or(&[], Vec::as_slice)
    }

    /// All of them, in no order.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<Operation>> {
        self.by_path.values().flatten()
    }
}

fn read_for_head(method: &Method) -> &Method {
    if method == Method::HEAD {
        &Method::GET
    } else {
        method
    }
}

/// Whether a path of a request has the shape of a declared one, as the router reads it: `{name}` stands for one
/// segment that is not empty, `{*name}` for the rest.
fn fits(declared: &str, requested: &str) -> bool {
    let mut wanted = declared.split('/');
    let mut given = requested.split('/');
    loop {
        let (part, segment) = match (wanted.next(), given.next()) {
            (None, None) => return true,
            (Some(part), Some(segment)) => (part, segment),
            _ => return false,
        };
        if part.starts_with("{*") {
            return !segment.is_empty();
        }
        let is_value = part.starts_with('{');
        let fits_value = is_value && !segment.is_empty();
        if !fits_value && part != segment {
            return false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fits;

    #[test]
    fn a_path_fits_the_declared_one_segment_by_segment() {
        for (declared, requested, expected) in [
            ("/api/auth/sign-in/email", "/api/auth/sign-in/email", true),
            ("/api/auth/sign-in/email", "/api/auth/sign-in/email/", false),
            ("/api/auth/sign-in/email", "/api/auth/sign-in", false),
            ("/api/auth/reset/{token}", "/api/auth/reset/a%2Fb", true),
            ("/api/auth/reset/{token}", "/api/auth/reset/", false),
            ("/api/auth/reset/{token}", "/api/auth/reset/a/b", false),
            ("/api/files/{*rest}", "/api/files/a/b", true),
            ("/api/files/{*rest}", "/api/files/", false),
            ("/api/auth/session", "/api/auth/{x}", false),
        ] {
            assert_eq!(
                fits(declared, requested),
                expected,
                "{requested} as {declared}"
            );
        }
    }
}
