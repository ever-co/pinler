// SPDX-License-Identifier: Apache-2.0
//! The routes of a module.

use axum::Router;
use axum::http::Method;
use axum::routing::MethodRouter;
use ever_pinler_plugin_api::tool::ToolPolicy;
use serde::Serialize;
use serde::de::DeserializeOwned;
use utoipa::openapi::path::{Operation, PathItem};
use utoipa::openapi::{Info, OpenApi, Paths};
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouter};

use crate::policy::{OperationPolicy, POLICY_EXTENSION, TOOL_EXTENSION};
use crate::rules::unreadable_patterns;

/// The routes of a module. A route is added together with its policy, so there is none without one.
///
/// ```text
/// ModuleRouter::new()
///     .route(routes!(list_words), OperationPolicy::new(AccessRule::signed_in(), ToolNote::new(LIST_WORDS)))
/// ```
///
/// Every call names one handler. Two methods of the same path are two calls.
pub struct ModuleRouter<S> {
    routes: OpenApiRouter<S>,
    operations: usize,
    problems: Vec<String>,
}

impl<S> std::fmt::Debug for ModuleRouter<S> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ModuleRouter({} operations)", self.operations)
    }
}

impl<S: Clone + Send + Sync + 'static> Default for ModuleRouter<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Clone + Send + Sync + 'static> ModuleRouter<S> {
    /// No routes yet.
    #[must_use]
    pub fn new() -> Self {
        let document = OpenApi::new(Info::new("", ""), Paths::new());
        Self {
            routes: OpenApiRouter::with_openapi(document),
            operations: 0,
            problems: Vec::new(),
        }
    }

    /// Adds one operation, given as `routes!(handler)`.
    #[must_use]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a policy is written where it is used"
    )]
    pub fn route(mut self, route: UtoipaMethodRouter<S>, policy: OperationPolicy) -> Self {
        let (schemas, mut paths, handler) = route;
        match sole_operation(&mut paths) {
            Ok(operation) => {
                describe(operation, &policy, &mut self.problems);
                self.routes = self.routes.routes((schemas, paths, handler));
                self.operations += 1;
            }
            Err(problem) => self.problems.push(problem),
        }
        self
    }

    /// Adds the routes of another part of the same module.
    #[must_use]
    pub fn merge(mut self, other: Self) -> Self {
        self.routes = self.routes.merge(other.routes);
        self.operations += other.operations;
        self.problems.extend(other.problems);
        self
    }

    /// How many operations it has.
    #[must_use]
    pub const fn operations(&self) -> usize {
        self.operations
    }

    /// What the host needs: the routes, their document, and what is wrong with them. The server starts with nothing
    /// wrong.
    pub fn into_parts(self) -> (Router<S>, OpenApi, Vec<String>) {
        let (router, document) = self.routes.split_for_parts();
        let mut problems = self.problems;
        problems.extend(unreadable_patterns(&document));
        problems.extend(decisions_without_a_page(&document));
        (router, document, problems)
    }
}

/// The operations that take a decision of a person in a way nobody can: the page does not begin at the web app, a value in
/// it is not in the path of the operation, or keys may say a yes that have no scope to call the operation. And those the
/// guard would let an assistant take, because only the note of their tool says that a person decides.
fn decisions_without_a_page(document: &OpenApi) -> Vec<String> {
    let problem = |(_, path, operation): (Method, &str, &Operation)| {
        let policy = policy_of(operation)?;
        let access = policy.access;
        let id = operation.operation_id.clone().unwrap_or_default();
        let Some(page) = access.page_of_a_person() else {
            let ToolPolicy::Tool(note) = policy.tool else {
                return None;
            };
            let name = note.decision.is_some().then_some(note.name)?;
            return Some(format!(
                "{id}: the note of {name} says that a person decides, and its rule does not. Name the page where they do \
                 with `a_person_decides_at`, or with `approves` when it records a yes"
            ));
        };
        let is_known = |segment: &str| {
            let is_a_value = segment.contains(['{', '}']);
            !is_a_value || path.split('/').any(|part| part == segment)
        };
        if !page.starts_with('/') || !page.split('/').all(is_known) {
            return Some(format!("{id}: nobody can open the page {page} from {path}"));
        }
        let keys_too = access.approves.as_ref().is_some_and(|yes| yes.keys_too);
        let is_shut = keys_too && access.integration_access.is_none();
        is_shut.then(|| format!("{id}: a key may approve and has no scope to call it"))
    };
    each_operation(document).filter_map(problem).collect()
}

fn describe(operation: &mut Operation, policy: &OperationPolicy, problems: &mut Vec<String>) {
    let id = operation.operation_id.clone().unwrap_or_default();
    if id.is_empty() {
        problems.push("an operation has no id".to_owned());
    }
    for (name, value) in [
        (POLICY_EXTENSION, to_json(policy)),
        (TOOL_EXTENSION, to_json(&policy.tool)),
    ] {
        match value {
            Ok(value) => {
                let extensions = operation.extensions.get_or_insert_default();
                extensions.insert(name.to_owned(), value);
            }
            Err(error) => problems.push(format!("{id}: {name} cannot be written: {error}")),
        }
    }
}

fn to_json(value: &impl Serialize) -> Result<serde_json::Value, serde_json::Error> {
    serde_json::to_value(value)
}

/// The one operation of a `routes!` call. With several paths in one call every handler would answer at every path.
pub(crate) fn sole_operation(paths: &mut Paths) -> Result<&mut Operation, String> {
    let names: Vec<String> = paths.paths.keys().cloned().collect();
    let found = paths.paths.values_mut().flat_map(operations_of);
    let mut found: Vec<&mut Operation> = found.collect();
    if found.len() != 1 {
        return Err(format!(
            "one call of `route` names {} operations at {}",
            found.len(),
            names.join(", ")
        ));
    }
    found.pop().ok_or_else(|| "no operation".to_owned())
}

/// Every operation of a path.
fn operations_of(item: &mut PathItem) -> impl Iterator<Item = &mut Operation> {
    [
        &mut item.get,
        &mut item.put,
        &mut item.post,
        &mut item.delete,
        &mut item.options,
        &mut item.head,
        &mut item.patch,
        &mut item.trace,
        &mut item.query,
    ]
    .into_iter()
    .filter_map(Option::as_mut)
}

/// Every operation of a document, to add to.
pub fn every_operation(document: &mut OpenApi) -> impl Iterator<Item = &mut Operation> {
    document.paths.paths.values_mut().flat_map(operations_of)
}

/// Every operation of a document with its method and its path.
pub fn each_operation(document: &OpenApi) -> impl Iterator<Item = (Method, &str, &Operation)> {
    document.paths.paths.iter().flat_map(|(path, item)| {
        [
            (Method::GET, &item.get),
            (Method::PUT, &item.put),
            (Method::POST, &item.post),
            (Method::DELETE, &item.delete),
            (Method::OPTIONS, &item.options),
            (Method::HEAD, &item.head),
            (Method::PATCH, &item.patch),
            (Method::TRACE, &item.trace),
        ]
        .into_iter()
        .filter_map(move |(method, operation)| {
            let operation = operation.as_ref()?;
            Some((method, path.as_str(), operation))
        })
    })
}

/// The policy and the tool note an operation of a document carries.
#[must_use]
pub fn policy_of(operation: &Operation) -> Option<OperationPolicy> {
    let mut policy: OperationPolicy = extension(operation, POLICY_EXTENSION)?;
    policy.tool = extension(operation, TOOL_EXTENSION)?;
    Some(policy)
}

fn extension<T: DeserializeOwned>(operation: &Operation, name: &str) -> Option<T> {
    let value = operation.extensions.as_ref()?.get(name)?;
    T::deserialize(value).ok()
}

/// Pages the server writes itself, for the few that work with scripts off. They are no operations of the API and stay
/// out of its document.
#[derive(Debug, Clone)]
pub struct PublicPages<S> {
    routes: Router<S>,
    paths: Vec<String>,
}

impl<S: Clone + Send + Sync + 'static> Default for PublicPages<S> {
    fn default() -> Self {
        Self {
            routes: Router::new(),
            paths: Vec::new(),
        }
    }
}

impl<S: Clone + Send + Sync + 'static> PublicPages<S> {
    /// Adds a page.
    #[must_use]
    pub fn page(mut self, path: &str, handler: MethodRouter<S>) -> Self {
        self.routes = self.routes.route(path, handler);
        self.paths.push(path.to_owned());
        self
    }

    /// The paths, so the host can refuse two owners of one.
    #[must_use]
    pub fn paths(&self) -> &[String] {
        &self.paths
    }

    /// The routes.
    pub fn into_router(self) -> Router<S> {
        self.routes
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use ever_pinler_core::access::{AccessRule, Audience};
    use ever_pinler_core::name::{ScopeName, ToolName};
    use ever_pinler_plugin_api::tool::ToolNote;
    use tower::ServiceExt;
    use utoipa_axum::routes;

    use super::*;
    use crate::policy::RequestKey;

    #[utoipa::path(get, path = "/v1/words", operation_id = "listWords")]
    async fn list_words() -> &'static str {
        "words"
    }

    #[utoipa::path(post, path = "/v1/words", operation_id = "addWord")]
    async fn add_word() -> &'static str {
        "added"
    }

    #[utoipa::path(post, path = "/v1/other", operation_id = "addOther")]
    async fn add_other() {}

    fn reads() -> OperationPolicy {
        let note = ToolNote::new(ToolName::from_static("list_words"));
        OperationPolicy::new(AccessRule::signed_in(), note)
    }

    fn adds() -> OperationPolicy {
        OperationPolicy::new(AccessRule::owners(), ToolPolicy::exempt("For people only."))
            .request_key(RequestKey::RecordAnswers { required: true })
    }

    #[tokio::test]
    async fn two_methods_of_a_path_answer_and_keep_their_own_policy() {
        let words = ModuleRouter::<()>::new()
            .route(routes!(list_words), reads())
            .route(routes!(add_word), adds());
        assert_eq!(words.operations(), 2);
        let (service, document, problems) = words.into_parts();
        assert_eq!(problems, Vec::<String>::new());

        let path = &document.paths.paths["/v1/words"];
        let post = policy_of(path.post.as_ref().expect("the post")).expect("a policy");
        assert_eq!(post, adds());
        assert_eq!(post.access.audience, Audience::Owners);
        let get = policy_of(path.get.as_ref().expect("the get")).expect("a policy");
        assert_eq!(get, reads());

        let request = Request::post("/v1/words")
            .body(Body::empty())
            .expect("a request");
        let answer = service.oneshot(request).await.expect("an answer");
        assert_eq!(answer.status(), StatusCode::OK);
    }

    #[test]
    fn a_pattern_that_cannot_be_read_stops_the_start() {
        #[derive(utoipa::ToSchema)]
        #[expect(dead_code, reason = "only its schema is looked at")]
        struct Word {
            #[schema(pattern = "^[a-z$")]
            text: String,
        }
        #[utoipa::path(put, path = "/v1/words", operation_id = "changeWord", request_body = Word)]
        async fn change_word() {}

        let router = ModuleRouter::<()>::new().route(routes!(change_word), adds());
        let (_, _, problems) = router.into_parts();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("^[a-z$"), "{}", problems[0]);
    }

    #[test]
    fn a_yes_names_a_page_with_values_of_its_own_path() {
        #[utoipa::path(
            post,
            path = "/v1/{project}/letters/{letter}",
            operation_id = "approveLetter"
        )]
        async fn approve_letter() {}

        let problems_by = |rule: AccessRule| {
            let policy = OperationPolicy::new(rule, ToolPolicy::exempt("For people only."));
            let router = ModuleRouter::<()>::new().route(routes!(approve_letter), policy);
            router.into_parts().2
        };
        let problems_of = |page: &str| {
            let recorded = problems_by(AccessRule::signed_in().approves(page));
            let decided = problems_by(AccessRule::signed_in().a_person_decides_at(page));
            assert_eq!(decided, recorded, "both name a page the same way");
            recorded
        };
        let known = problems_of("/projects/{project}/letters/{letter}");
        assert_eq!(known, Vec::<String>::new());
        for page in [
            "/{workspace}/letters/{letter}",
            "/projects/letters/{id}",
            "/letters/no-{letter}",
            "letters",
        ] {
            let expected = format!(
                "approveLetter: nobody can open the page {page} from /v1/{{project}}/letters/{{letter}}"
            );
            assert_eq!(problems_of(page), [expected]);
        }
    }

    #[test]
    fn a_key_that_may_approve_needs_a_scope_to_call_the_operation() {
        #[utoipa::path(post, path = "/v1/letters", operation_id = "approveLetters")]
        async fn approve_letters() {}

        let problems_of = |rule: AccessRule| {
            let policy = OperationPolicy::new(rule, ToolPolicy::exempt("For people only."));
            let router = ModuleRouter::<()>::new().route(routes!(approve_letters), policy);
            router.into_parts().2
        };
        let rule = AccessRule::signed_in().approves("/letters");
        let rule = rule.approving_keys_too();
        let expected = "approveLetters: a key may approve and has no scope to call it";
        assert_eq!(problems_of(rule.clone()), [expected]);
        let read = ScopeName::from_static("read");
        assert_eq!(problems_of(rule.integration(read)), Vec::<String>::new());
    }

    #[test]
    fn a_tool_that_says_a_person_decides_needs_a_rule_that_says_it_too() {
        let problems_by = |rule: AccessRule| {
            let note = ToolNote::new(ToolName::from_static("add_word"));
            let policy = OperationPolicy::new(rule, note.a_person_decides("Adds this word."));
            let router = ModuleRouter::<()>::new().route(routes!(add_word), policy);
            router.into_parts().2
        };
        let forgotten = problems_by(AccessRule::signed_in());
        assert_eq!(forgotten.len(), 1);
        assert!(
            forgotten[0].starts_with("addWord: the note of add_word says that a person decides"),
            "{}",
            forgotten[0]
        );
        for rule in [
            AccessRule::signed_in().a_person_decides_at("/words"),
            AccessRule::signed_in().approves("/words"),
        ] {
            assert_eq!(problems_by(rule), Vec::<String>::new());
        }
    }

    #[test]
    fn two_paths_in_one_call_are_refused() {
        let router = ModuleRouter::<()>::new().route(routes!(list_words, add_other), reads());
        let (_, document, problems) = router.into_parts();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("2 operations"), "{}", problems[0]);
        assert!(document.paths.paths.is_empty());
    }
}
