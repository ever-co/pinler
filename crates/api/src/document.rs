// SPDX-License-Identifier: Apache-2.0
//! The API document of the modules together: what they declare, and what is the same for every operation.

use std::collections::BTreeSet;

use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::name::ModuleId;
use ever_pinler_http::{
    OperationPolicy, PROBLEM_MEDIA_TYPE, RateClass, each_operation, every_operation, policy_of,
};
use ever_pinler_module_api::Module;
use serde_json::Value;
use utoipa::openapi::path::Operation;
use utoipa::openapi::security::{
    ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityRequirement, SecurityScheme,
};
use utoipa::openapi::tag::{Tag, TagBuilder};
use utoipa::openapi::{
    ComponentsBuilder, ContentBuilder, InfoBuilder, LicenseBuilder, OpenApi, OpenApiBuilder, Ref,
    RefOr, ResponseBuilder, ServerBuilder,
};
use utoipa::{PartialSchema as _, ToSchema};

use crate::clashes::clashes;
use crate::routes::ApiProblems;

/// The names of the old document, which the clients of other people use.
const BY_KEY: &str = "tenantBearer";
const BY_BROWSER: &str = "browserCookie";
const BY_LINK: &str = "linkBearer";
/// The schema and the response every operation shares.
const PROBLEM: &str = "Problem";
/// Stands for what the server itself declares.
const HOST: ModuleId = ModuleId::from_static("host");
/// Operations of the pages of an installation. They are not described to the public.
const NOT_PUBLIC: &str = "/v1/platform/";
/// The member of the document that lists the tools of code alone.
const LONE_TOOLS: &str = "x-pinler-lone-tools";

/// What one module declares.
#[derive(Clone)]
pub(crate) struct Described {
    pub module: ModuleId,
    pub document: OpenApi,
    pub problems: Vec<String>,
    pub tag: Tag,
}

/// What every refusal and every failure looks like. `more` members belong to single codes.
#[derive(ToSchema)]
#[schema(as = Problem)]
#[expect(dead_code, reason = "only its schema is used")]
struct ProblemView {
    /// The HTTP status.
    status: u16,
    /// A stable word for programs, for example `module_off`.
    code: String,
    /// The sentence a person reads.
    message: String,
    /// What is wrong with the members of the request, when that is the reason.
    errors: Option<Vec<FieldProblemView>>,
}

#[derive(ToSchema)]
#[schema(as = FieldProblem)]
#[expect(dead_code, reason = "only its schema is used")]
struct FieldProblemView {
    /// Where it is, as the path of member names joined by dots.
    path: String,
    /// What is wrong, in words for a person.
    message: String,
}

/// The document of the API these modules have together. It needs neither a database nor a running module.
pub fn document<'a>(
    modules: impl IntoIterator<Item = &'a dyn Module>,
) -> Result<OpenApi, ApiProblems> {
    let modules: Vec<&dyn Module> = modules.into_iter().collect();
    let described: Vec<Described> = modules
        .iter()
        .map(|module| {
            let (_, document, problems) = module.router().into_parts();
            Described::new(module.id(), document, problems).titled(*module)
        })
        .collect();
    let mut whole = joined(&described)?;
    let lone = lone_tools(&modules).map_err(|problem| ApiProblems(vec![problem]))?;
    if !lone.is_empty() {
        let extensions = whole.extensions.get_or_insert_default();
        extensions.insert(LONE_TOOLS.to_owned(), Value::Array(lone));
    }
    Ok(whole)
}

/// The tools of code alone, with no operation behind them: their notes, each with its module and its input, by name.
/// The checks of the tool names and of the tool contract read them here, as they read the note of an operation.
fn lone_tools(modules: &[&dyn Module]) -> Result<Vec<Value>, String> {
    let mut tools = Vec::new();
    for module in modules {
        for handler in module.tool_handlers() {
            let Some(tool) = handler.alone else { continue };
            let mut note = serde_json::to_value(&tool.note).map_err(|error| error.to_string())?;
            if let Value::Object(members) = &mut note {
                members.insert("module".to_owned(), Value::from(module.id().as_str()));
                members.insert("inputSchema".to_owned(), tool.input.to_value());
            }
            tools.push((tool.note.name.as_str().to_owned(), note));
        }
    }
    tools.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(tools.into_iter().map(|(_, note)| note).collect())
}

impl Described {
    pub(crate) fn new(module: ModuleId, document: OpenApi, problems: Vec<String>) -> Self {
        let tag = Tag::new(module.as_str());
        Self {
            module,
            document,
            problems,
            tag,
        }
    }

    pub(crate) fn titled(mut self, module: &dyn Module) -> Self {
        let manifest = module.manifest();
        self.tag = TagBuilder::new()
            .name(manifest.title)
            .description(Some(manifest.summary))
            .build();
        self
    }
}

/// One document of several, or everything that keeps them apart.
pub(crate) fn joined(modules: &[Described]) -> Result<OpenApi, ApiProblems> {
    let mut whole = general();
    let host = Described::new(HOST, whole.clone(), Vec::new());
    let own = modules.iter().flat_map(|described| {
        let problems = described.problems.iter();
        problems.map(|problem| format!("{}: {problem}", described.module))
    });
    let mut problems: Vec<String> = own.collect();
    problems.extend(modules.iter().flat_map(without_policy));
    problems.extend(modules.iter().flat_map(links_without_attempts));
    problems.extend(clashes(std::iter::once(&host).chain(modules)));
    if !problems.is_empty() {
        return Err(ApiProblems(problems));
    }
    for described in modules {
        let mut document = described.document.clone();
        for operation in every_operation(&mut document) {
            complete(operation, &described.tag);
        }
        whole.merge(document);
        whole
            .tags
            .get_or_insert_default()
            .push(described.tag.clone());
    }
    Ok(whole)
}

/// The operations that say nothing about who may call them. The document would tell every client that they need no
/// credential.
fn without_policy(described: &Described) -> Vec<String> {
    let operations = each_operation(&described.document);
    let silent = operations.filter(|(_, _, operation)| policy_of(operation).is_none());
    let module = &described.module;
    let named = silent.map(|(method, path, _)| {
        format!("{module}: {method} {path} says nothing about who may call it")
    });
    named.collect()
}

/// The operations that open a link without the limit of attempts. A wrong link answers before any other limit is taken,
/// so links could be guessed as fast as a client can ask.
fn links_without_attempts(described: &Described) -> Vec<String> {
    let operations = each_operation(&described.document);
    let fast = operations.filter(|(_, _, operation)| {
        let policy = policy_of(operation);
        let opens_a_link = |policy: &OperationPolicy| {
            matches!(policy.access.credential, CredentialNeed::PublicLink(_))
        };
        policy.is_some_and(|policy| opens_a_link(&policy) && policy.rate != RateClass::Attempt)
    });
    let module = &described.module;
    let named = fast.map(|(method, path, _)| {
        format!("{module}: {method} {path} opens a link, so it takes the limit of attempts")
    });
    named.collect()
}

/// What the server adds whatever the modules are.
fn general() -> OpenApi {
    let licence = LicenseBuilder::new()
        .name("Apache License 2.0")
        .identifier(Some("Apache-2.0"));
    let info = InfoBuilder::new()
        .title("Ever Pinler research API")
        .version("0.1.0")
        .description(Some(
            "Collect search and AI visibility evidence, manage research plans and compare measurements.",
        ))
        .license(Some(licence.build()));
    let server = ServerBuilder::new()
        .url("/")
        .description(Some("Current API deployment"));
    let problem = ContentBuilder::new().schema(Some(Ref::from_schema_name(PROBLEM)));
    let refused = ResponseBuilder::new()
        .description("A refusal or a failure. `message` is the sentence a person reads.")
        .content(PROBLEM_MEDIA_TYPE, problem.build());
    let components = ComponentsBuilder::new()
        .schema(PROBLEM, ProblemView::schema())
        .schema("FieldProblem", FieldProblemView::schema())
        .response(PROBLEM, refused.build())
        .security_scheme(BY_KEY, bearer("A key of the workspace: one the operator set, or one a person made for another program."))
        .security_scheme(BY_LINK, bearer("The token of a link. It opens one record and nothing else."))
        .security_scheme(BY_BROWSER, SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::with_description(
            "pinler_session",
            "The session of a browser. It counts on the address of the app, where every path starts with `/api`.",
        ))));
    OpenApiBuilder::new()
        .info(info.build())
        .servers(Some([server.build()]))
        .components(Some(components.build()))
        .build()
}

fn bearer(description: &str) -> SecurityScheme {
    let scheme = HttpBuilder::new().scheme(HttpAuthScheme::Bearer);
    SecurityScheme::Http(scheme.description(Some(description)).build())
}

/// Adds what follows from the policy of an operation, and the answer every operation can give.
fn complete(operation: &mut Operation, tag: &Tag) {
    operation.tags.get_or_insert_with(|| vec![tag.name.clone()]);
    operation.security = Some(ways_in(operation));
    let refused = RefOr::Ref(Ref::from_response_name(PROBLEM));
    let answers = &mut operation.responses.responses;
    answers.entry("default".to_owned()).or_insert(refused);
}

/// The credentials an operation takes, one of them at a time. An empty one says that it can be called without any.
fn ways_in(operation: &Operation) -> Vec<SecurityRequirement> {
    let Some(policy) = policy_of(operation) else {
        return Vec::new();
    };
    let way = |name: &str| SecurityRequirement::new(name, Vec::<String>::new());
    let browser = policy.access.browser.then(|| way(BY_BROWSER));
    let without = match policy.access.credential {
        CredentialNeed::None => return Vec::new(),
        CredentialNeed::PublicLink(_) => return vec![way(BY_LINK)],
        CredentialNeed::Optional => Some(SecurityRequirement::default()),
        CredentialNeed::Required => None,
    };
    without
        .into_iter()
        .chain([way(BY_KEY)])
        .chain(browser)
        .collect()
}

/// The document as a file, the same every time.
pub fn to_text(document: &OpenApi) -> Result<String, serde_json::Error> {
    // The way through a value sorts the members. The extensions of an operation have no order of their own.
    let value = serde_json::to_value(document)?;
    Ok(serde_json::to_string_pretty(&value)? + "\n")
}

/// The document the public gets: without the operations of the pages of an installation, and without the schemas only
/// those use.
pub fn published(document: &OpenApi) -> Result<Value, serde_json::Error> {
    let mut document = document.clone();
    document
        .paths
        .paths
        .retain(|path, _| !path.starts_with(NOT_PUBLIC));
    let mut value = serde_json::to_value(document)?;
    let used = used_schemas(&value);
    if let Some(schemas) = value
        .pointer_mut("/components/schemas")
        .and_then(Value::as_object_mut)
    {
        schemas.retain(|name, _| used.contains(name));
    }
    Ok(value)
}

/// The names of the schemas something outside the schemas needs, and those these need in turn.
fn used_schemas(document: &Value) -> BTreeSet<String> {
    let mut open = Vec::new();
    for part in ["/paths", "/components/responses"] {
        open.extend(document.pointer(part).map_or_default(named_schemas));
    }
    let mut used = BTreeSet::new();
    while let Some(name) = open.pop() {
        let schema = document.pointer(&format!("/components/schemas/{name}"));
        if used.insert(name) {
            open.extend(schema.map_or_default(named_schemas));
        }
    }
    used
}

/// Every schema a part of the document points at.
fn named_schemas(part: &Value) -> Vec<String> {
    match part {
        Value::Object(members) => {
            let named = members.get("$ref").and_then(Value::as_str);
            let named = named.and_then(|named| named.strip_prefix("#/components/schemas/"));
            let below = members.values().flat_map(named_schemas);
            named.map(str::to_owned).into_iter().chain(below).collect()
        }
        Value::Array(entries) => entries.iter().flat_map(named_schemas).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use utoipa::openapi::path::{HttpMethod, OperationBuilder, PathItem};
    use utoipa::openapi::{OpenApiBuilder, PathsBuilder};

    use super::*;

    #[test]
    fn an_operation_without_a_policy_is_refused() {
        let operation = OperationBuilder::new()
            .operation_id(Some("readBare"))
            .summary(Some("Reads what is bare."));
        let item = PathItem::new(HttpMethod::Get, operation.build());
        let paths = PathsBuilder::new().path("/v1/bare", item);
        let document = OpenApiBuilder::new().paths(paths.build()).build();
        let bare = Described::new(ModuleId::from_static("bare"), document, Vec::new());
        let refused = joined(&[bare]).err().map(|problems| problems.0);
        let named = "bare: GET /v1/bare says nothing about who may call it".to_owned();
        assert_eq!(refused, Some(vec![named]));
    }
}
