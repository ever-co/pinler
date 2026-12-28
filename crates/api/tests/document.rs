// SPDX-License-Identifier: Apache-2.0
//! The API document of this build, and what the server adds to what a module declares.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_api::{compose, document, published, to_text};
use ever_pinler_core::access::{AccessRule, CredentialNeed};
use ever_pinler_core::name::{LinkKind, ModuleId, ToolName};
use ever_pinler_http::{
    ModuleRouter, OperationPolicy, RateClass, each_operation, policy_of, routes,
};
use ever_pinler_module_api::{AgentTool, Module, ModuleContext, OfferedTool, tools_of};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote, ToolPolicy};
use serde::Serialize;
use serde_json::{Value, json};
use utoipa::ToSchema;
use utoipa::openapi::OpenApi;

/// The file every client is made from.
const COMMITTED: &str = "../../contracts/openapi/pinler-api.v1.json";

#[derive(Serialize, ToSchema)]
struct Word {
    text: String,
    kind: Kind,
}

#[derive(Serialize, ToSchema)]
struct Kind {
    name: String,
}

#[derive(Serialize, ToSchema)]
struct Switch {
    on: bool,
}

#[utoipa::path(get, path = "/v1/words", operation_id = "listWords", responses((status = 200, body = [Word])))]
async fn list_words() {}

#[utoipa::path(get, path = "/v1/words/count", operation_id = "countWords", responses((status = 200)))]
async fn count_words() {}

#[utoipa::path(get, path = "/v1/shared/{token}", operation_id = "readShared", responses((status = 200)))]
async fn read_shared() {}

#[utoipa::path(post, path = "/v1/sign-in", operation_id = "signIn", responses((status = 200)))]
async fn sign_in() {}

#[utoipa::path(get, path = "/v1/platform/switch", operation_id = "readSwitch", responses((status = 200, body = Switch)))]
async fn read_switch() {}

struct Words;

impl Module for Words {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("words")
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(self.id(), "Words", "Keeps words.", Version::new(0, 1, 0))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        let exempt = |access| OperationPolicy::new(access, ToolPolicy::exempt("a test"));
        let tool = ToolNote::new(ToolName::from_static("list_words"));
        let link = AccessRule::link(LinkKind::from_static("word"));
        let nobody = AccessRule::anyone().credential(CredentialNeed::None);
        ModuleRouter::new()
            .route(
                routes!(list_words),
                OperationPolicy::new(AccessRule::signed_in().browser_too(), tool),
            )
            .route(
                routes!(count_words),
                exempt(AccessRule::anyone().not_from_browser()),
            )
            .route(routes!(read_shared), exempt(link).rate(RateClass::Attempt))
            .route(routes!(sign_in), exempt(nobody))
            .route(routes!(read_switch), exempt(AccessRule::owners()))
    }
}

fn of_words() -> OpenApi {
    let words: Arc<dyn Module> = Arc::new(Words);
    document([words.as_ref()]).expect("a document")
}

fn of_this_build() -> OpenApi {
    let registry = compose();
    document(registry.modules().iter().map(AsRef::as_ref)).expect("a document")
}

#[test]
fn an_operation_says_which_credential_it_takes() {
    let text = to_text(&of_words()).expect("a text");
    let document: Value = serde_json::from_str(&text).expect("a document");
    let (key, browser) = (
        json!({ "tenantBearer": [] }),
        json!({ "browserCookie": [] }),
    );
    for (path, method, expected) in [
        ("/v1/words", "get", json!([key, browser])),
        ("/v1/words/count", "get", json!([{}, key])),
        ("/v1/shared/{token}", "get", json!([{ "linkBearer": [] }])),
        ("/v1/sign-in", "post", json!([])),
    ] {
        let operation = &document["paths"][path][method];
        assert_eq!(operation["security"], expected, "{path}");
        assert_eq!(operation["tags"], json!(["Words"]), "{path}");
        let refused = &operation["responses"]["default"]["$ref"];
        assert_eq!(refused, "#/components/responses/Problem", "{path}");
    }
    let tag = json!([{ "name": "Words", "description": "Keeps words." }]);
    assert_eq!(document["tags"], tag);
}

#[test]
fn the_public_hears_nothing_about_the_pages_of_an_installation() {
    let public = published(&of_words()).expect("a document");
    assert!(public["paths"]["/v1/words"].is_object());
    assert!(public["paths"]["/v1/platform/switch"].is_null());
    let schemas = public["components"]["schemas"]
        .as_object()
        .expect("schemas");
    let names: Vec<&str> = schemas.keys().map(String::as_str).collect();
    assert_eq!(names, ["FieldProblem", "Kind", "Problem", "Word"]);
    assert!(!public.to_string().contains("witch"), "{public}");
}

#[test]
fn every_operation_of_this_build_is_described() {
    for (method, path, operation) in each_operation(&of_this_build()) {
        let call = format!("{method} {path}");
        assert!(
            policy_of(operation).is_some(),
            "{call} says nothing about who may call it"
        );
        assert!(
            operation.security.is_some(),
            "{call} says nothing about credentials"
        );
        assert!(operation.summary.is_some(), "{call} has no summary");
    }
}

/// How the name of a tool begins that stands for the word of a person, takes it back, puts something before others or
/// lifts a block.
const WORDS_OF_A_PERSON: [&str; 9] = [
    "approve_",
    "publish_",
    "send_",
    "submit_",
    "enable_",
    "unblock_",
    "lift_",
    "allow_",
    "withdraw_",
];
/// The tools of such a name a model may run at once, each with the reason.
const RUN_AT_ONCE: [(&str, &str); 3] = [
    (
        "send_chat_message",
        "It asks a model a question. The chat never gives its model its own tools, and a step of the answer that needs a yes waits for it.",
    ),
    (
        "submit_pitch_draft",
        "It keeps the text an agent wrote as a draft and takes an approval away. Nothing goes out before a person approves that exact text.",
    ),
    (
        "submit_article_draft",
        "It keeps the article an agent wrote as a new version and takes an approval away. Nothing is published before a person approves that exact text.",
    ),
];

fn asks_first(tool: &AgentTool) -> bool {
    let offered = OfferedTool {
        name: tool.note.name.to_string(),
        module: tool.module.clone(),
        description: tool.description.clone(),
        input: tool.input.clone(),
        hints: tool.hints,
        priced_by: tool.note.priced_by.as_ref().map(ToString::to_string),
        decision: tool.note.decision.clone(),
        change: tool.note.change.clone(),
        outside_text: tool.note.may_hold_outside_text(),
    };
    offered.asks_first()
}

/// The tools a model could run in the name of a person without asking.
fn unasked(tools: &[AgentTool]) -> Vec<&str> {
    let unasked = tools.iter().filter(|tool| {
        let name = tool.note.name.as_str();
        WORDS_OF_A_PERSON.iter().any(|word| name.starts_with(word))
            && !RUN_AT_ONCE.iter().any(|(allowed, _)| *allowed == name)
            && !asks_first(tool)
    });
    unasked.map(|tool| tool.note.name.as_str()).collect()
}

#[test]
fn no_model_approves_publishes_or_sends_in_the_name_of_a_person() {
    let registry = compose();
    let modules = registry.modules().iter();
    let tools: Vec<AgentTool> = modules
        .flat_map(|module| tools_of(module.as_ref()).0)
        .collect();
    assert_eq!(
        unasked(&tools),
        Vec::<&str>::new(),
        "give the note of the tool `.a_person_decides(..)`, or name it in RUN_AT_ONCE with the reason"
    );
    for (name, reason) in RUN_AT_ONCE {
        let there = tools.iter().any(|tool| tool.note.name.as_str() == name);
        assert!(there, "RUN_AT_ONCE names {name}, which is no tool any more");
        assert!(reason.len() > 40, "{name} needs a reason");
    }
}

#[test]
fn a_decision_about_a_version_compares_its_hash() {
    let registry = compose();
    let modules = registry.modules().iter();
    let tools = modules.flat_map(|module| tools_of(module.as_ref()).0);
    let takes_a_hash = |tool: &AgentTool| tool.input["properties"].get("contentHash").is_some();
    let decided = tools.filter(|tool| tool.note.decision.is_some() && takes_a_hash(tool));
    let mut compared = 0;
    for tool in decided {
        let version = tool.note.decision.and_then(|decision| decision.version);
        let name = tool.note.name;
        assert_eq!(
            version.as_deref(),
            Some("contentHash"),
            "{name}: `.version(..)`"
        );
        compared += 1;
    }
    assert!(compared >= 2, "an entry and a press release");
}

#[test]
fn a_tool_that_approves_and_stays_inside_needs_the_mark() {
    let inside = ToolHints::writes().destructive(false).open_world(false);
    let of = |name: &'static str| ToolNote::new(ToolName::from_static(name)).hints(inside);
    let tool = |note: ToolNote| AgentTool {
        module: ModuleId::from_static("words"),
        description: String::new(),
        hints: inside,
        input: json!({ "type": "object" }),
        places: BTreeMap::new(),
        access: AccessRule::signed_in(),
        operation: None,
        note,
    };
    let tools = [
        tool(of("approve_word")),
        tool(of("withdraw_approval_of_word")),
        tool(of("publish_word").a_person_decides("Publishes this word.")),
        tool(of("send_word").priced_by(ToolName::from_static("price_word"))),
        tool(of("send_chat_message")),
        tool(of("add_word")),
        tool(of("unblock_word")),
    ];
    assert_eq!(
        unasked(&tools),
        ["approve_word", "withdraw_approval_of_word", "unblock_word"]
    );
}

#[test]
fn the_committed_document_is_the_one_of_this_build() {
    let document = of_this_build();
    let committed = std::fs::read_to_string(COMMITTED).ok();
    let committed = committed.map(|text| text.replace("\r\n", "\n"));
    if each_operation(&document).next().is_none() {
        assert!(
            committed.is_none(),
            "no client can be made from a document without an operation"
        );
        return;
    }
    let text = to_text(&document).expect("a text");
    let committed = committed.unwrap_or_default();
    assert!(
        committed == text,
        "the API changed: run `just openapi` and look at what it writes. The first change:\n  committed: {}\n  build:     {}",
        around_the_change(&committed, &text),
        around_the_change(&text, &committed)
    );
}

/// What `text` has where it stops being like `other`, with a little of what comes before.
fn around_the_change(text: &str, other: &str) -> String {
    let pairs = text.chars().zip(other.chars());
    let same = pairs.take_while(|(one, two)| one == two).count();
    text.chars()
        .skip(same.saturating_sub(120))
        .take(280)
        .collect()
}
