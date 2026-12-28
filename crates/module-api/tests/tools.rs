// SPDX-License-Identifier: Apache-2.0
//! How the operations of a module become agent tools.

use ever_pinler_core::access::AccessRule;
use ever_pinler_core::async_trait;
use ever_pinler_core::name::{ModuleId, ToolName};
use ever_pinler_http::{ModuleRouter, OperationPolicy, routes};
use ever_pinler_module_api::{
    AgentTool, LoneTool, Module, ModuleContext, ToolHandlerDecl, tools_of,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::tool::{
    HandlerTurn, Member, ToolCalls, ToolHandler, ToolHints, ToolNote, ToolPolicy, ToolRefusal,
    ToolStep,
};
use serde_json::{Map, Value, json};
use utoipa::ToSchema;

#[derive(ToSchema)]
#[expect(dead_code, reason = "only its schema is looked at")]
struct Order {
    /// What to print.
    words: Vec<Word>,
    /// How many copies.
    copies: Option<u8>,
    /// The printer.
    printer: String,
}

#[derive(ToSchema)]
#[expect(dead_code, reason = "only its schema is looked at")]
struct Word {
    text: String,
}

/// Prints words.
///
/// A person picks them up.
#[utoipa::path(
    post,
    path = "/v1/shelves/{id}/orders",
    operation_id = "printWords",
    params(
        ("id" = String, Path, description = "The shelf."),
        ("paper" = Option<String>, Query),
        ("Idempotency-Key" = Option<String>, Header),
    ),
    request_body = Order
)]
async fn print_words() {}

/// Lists shelves.
#[utoipa::path(get, path = "/v1/shelves", operation_id = "listShelves")]
async fn list_shelves() {}

#[utoipa::path(delete, path = "/v1/shelves/{id}", operation_id = "removeShelf", params(("id" = String, Path)))]
async fn remove_shelf() {}

struct Says;

#[async_trait]
impl ToolHandler for Says {
    async fn run(&self, _: Map<String, Value>, _: &dyn ToolCalls) -> Result<ToolStep, ToolRefusal> {
        Ok(ToolStep::Answer(Value::Null))
    }
}

struct Shelves(fn() -> ToolNote);

/// The same shelves, where printing records a yes.
struct Approvals(fn() -> ToolNote);

impl Module for Approvals {
    fn id(&self) -> ModuleId {
        Shelves(self.0).id()
    }

    fn manifest(&self) -> Manifest {
        Shelves(self.0).manifest()
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        let access = AccessRule::signed_in().approves("/shelves/{id}");
        let print = OperationPolicy::new(access, (self.0)());
        let list = OperationPolicy::new(AccessRule::signed_in(), note("list_shelves"));
        ModuleRouter::new()
            .route(routes!(print_words), print)
            .route(routes!(list_shelves), list)
    }
}

impl Module for Shelves {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("shelves")
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(self.id(), "Shelves", "Holds.", Version::new(0, 1, 0))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        let owners = AccessRule::owners();
        let remove = ToolPolicy::exempt("For people.");
        ModuleRouter::new()
            .route(
                routes!(print_words),
                OperationPolicy::new(owners.clone(), (self.0)()),
            )
            .route(
                routes!(list_shelves),
                OperationPolicy::new(AccessRule::signed_in(), note("list_shelves")),
            )
            .route(routes!(remove_shelf), OperationPolicy::new(owners, remove))
    }

    fn tool_handlers(&self) -> Vec<ToolHandlerDecl> {
        let help = LoneTool {
            note: note("help").description("Explains."),
            input: schemars::json_schema!({ "type": "object" }),
            access: AccessRule::signed_in(),
        };
        vec![ToolHandlerDecl::alone(help, Says)]
    }
}

fn note(name: &'static str) -> ToolNote {
    ToolNote::new(ToolName::from_static(name))
}

fn print() -> ToolNote {
    note("print_words")
        .rename(Member::path("id"), "shelfId")
        .rename(Member::header("Idempotency-Key"), "requestKey")
        .constant(Member::body("printer"), "front desk")
        .hide(Member::query("paper"))
        .default("copies", 1)
}

fn found(note: fn() -> ToolNote) -> (Vec<AgentTool>, Vec<String>) {
    tools_of(&Shelves(note))
}

#[test]
fn a_tool_offers_the_values_of_its_operation_as_one_flat_object() {
    let (tools, problems) = found(print);
    assert_eq!(problems, Vec::<String>::new());
    let print = tools
        .iter()
        .find(|tool| tool.note.name.as_str() == "print_words");
    let print = print.expect("the tool");
    let string_or_null = json!({ "type": ["string", "null"] });
    let expected = json!({
        "type": "object",
        "properties": {
            "shelfId": { "type": "string", "description": "The shelf." },
            "requestKey": string_or_null,
            "copies": {
                "type": ["integer", "null"],
                "format": "int32",
                "minimum": 0,
                "description": "How many copies.",
                "default": 1,
            },
            "words": {
                "type": "array",
                "items": { "$ref": "#/$defs/Word" },
                "description": "What to print.",
            },
        },
        "required": ["shelfId", "words"],
        "$defs": {
            "Word": {
                "type": "object",
                "required": ["text"],
                "properties": { "text": { "type": "string" } },
            },
        },
    });
    assert_eq!(print.input, expected);
    let operation = print.operation.as_ref().expect("an operation");
    assert_eq!(operation.id, "printWords");
    assert_eq!(operation.method.as_str(), "POST");
    assert_eq!(operation.path, "/v1/shelves/{id}/orders");
    assert!(operation.takes_body);
    let places = print
        .places
        .iter()
        .map(|(name, member)| (name.as_str(), member.as_str()));
    let expected = [
        ("copies", "body.copies"),
        ("requestKey", "header.Idempotency-Key"),
        ("shelfId", "path.id"),
        ("words", "body.words"),
    ];
    assert_eq!(places.collect::<Vec<_>>(), expected);
}

#[test]
fn what_a_note_does_not_say_comes_from_the_operation() {
    let (tools, _) = found(print);
    let names = tools.iter().map(|tool| tool.note.name.as_str());
    let mut names: Vec<&str> = names.collect();
    names.sort_unstable();
    assert_eq!(names, ["help", "list_shelves", "print_words"]);
    for tool in &tools {
        let (description, hints) = match tool.note.name.as_str() {
            "list_shelves" => ("Lists shelves.", ToolHints::reads()),
            "print_words" => ("Prints words. A person picks them up.", ToolHints::writes()),
            _ => ("Explains.", ToolHints::default()),
        };
        assert_eq!(tool.description, description);
        assert_eq!(tool.hints, hints);
        assert_eq!(tool.module.as_str(), "shelves");
    }
}

#[test]
fn a_note_that_does_not_fit_its_operation_is_a_problem() {
    let (_, problems) = found(|| print().rename(Member::query("size"), "size"));
    assert_eq!(
        problems,
        ["the note of print_words names query.size: it is no value of the operation"]
    );
    let (_, problems) = found(|| print().rename(Member::body("words"), "shelfId"));
    assert_eq!(problems.len(), 1, "{problems:?}");
    let hides = || print().hide(Member::body("words"));
    assert_eq!(found(hides).1.len(), 1);
    let (_, problems) = found(|| {
        print()
            .hide(Member::body("words"))
            .handler(HandlerTurn::Instead)
    });
    assert_eq!(problems, Vec::<String>::new());
}

#[test]
fn a_tool_is_priced_only_by_a_tool_of_its_module_that_reads() {
    let (tools, problems) = found(|| print().priced_by(ToolName::from_static("list_shelves")));
    assert_eq!(problems, Vec::<String>::new());
    let printing = tools
        .iter()
        .find(|tool| tool.note.name.as_str() == "print_words");
    let pricer = printing.and_then(|tool| tool.note.priced_by.as_ref());
    assert_eq!(pricer.map(ToolName::as_str), Some("list_shelves"));
    let (_, problems) = found(|| print().priced_by(ToolName::from_static("help")));
    assert_eq!(
        problems,
        ["the tool print_words is priced by help, which is no tool of its module that reads"]
    );
    let (_, problems) = found(|| print().priced_by(ToolName::from_static("price_words")));
    assert_eq!(problems.len(), 1, "{problems:?}");
}

fn decided_on(reader: &'static str) -> ToolNote {
    let decision = Decision::new("Prints these words.").read_by(ToolName::from_static(reader));
    print().a_person_decides(decision.shows("Shelf", "name"))
}

#[test]
fn a_decision_is_shown_only_by_a_tool_of_its_module_that_reads_from_the_same_inputs() {
    let (tools, problems) = found(|| decided_on("list_shelves"));
    assert_eq!(problems, Vec::<String>::new());
    let printing = tools
        .iter()
        .find(|tool| tool.note.name.as_str() == "print_words");
    let decision = printing.and_then(|tool| tool.note.decision.as_ref());
    let words = decision.map(|decision| decision.words.as_str());
    assert_eq!(words, Some("Prints these words."));
    let (_, problems) = found(|| decided_on("help"));
    assert_eq!(
        problems,
        [
            "the tool print_words shows its decision with help, which is no tool of its module that reads from the same inputs"
        ]
    );
    let (_, problems) = found(|| {
        let decision = Decision::new("Prints these words.").shows("Shelf", "name");
        print().a_person_decides(decision.shows("Ink", "input.ink"))
    });
    assert_eq!(
        problems,
        [
            "the tool print_words shows name with its decision, which stands nowhere",
            "the tool print_words shows input.ink with its decision, which stands nowhere",
        ]
    );
}

fn changes_what_stands_at(path: &'static str) -> ToolNote {
    let change = Decision::new("Prints these words.");
    let change = change.read_by(ToolName::from_static("list_shelves"));
    print().changes(change.shows("Shelf", path))
}

#[test]
fn a_change_is_read_like_a_decision_and_its_entry_is_chosen_by_an_input_of_the_call() {
    let (_, problems) = found(|| changes_what_stands_at("[id=input.words].name"));
    assert_eq!(problems, Vec::<String>::new());
    let (_, problems) = found(|| changes_what_stands_at("[id=input.ink].name"));
    assert_eq!(
        problems,
        ["the tool print_words shows [id=input.ink].name with its decision, which stands nowhere"]
    );
}

#[test]
fn a_decision_says_what_it_is_about_and_compares_a_version_it_can_read() {
    let silent = "the tool print_words lets a person decide without showing them what: name a value that says it";
    let (_, problems) = found(|| print().a_person_decides("Prints these words."));
    assert_eq!(problems, [silent]);
    let (_, problems) = found(|| {
        let decision = Decision::new("Prints these words.");
        print().a_person_decides(decision.read_by(ToolName::from_static("list_shelves")))
    });
    assert_eq!(problems, [silent]);
    let (_, problems) = found(|| {
        let decision = Decision::new("Prints these words.")
            .read_by(ToolName::from_static("list_shelves"))
            .shows("Shelf", "name");
        print().a_person_decides(decision.version("contentHash"))
    });
    assert_eq!(
        problems,
        [
            "the tool print_words compares the version of its decision by contentHash, which it does not take or nothing reads"
        ]
    );
}

#[test]
fn a_tool_that_approves_says_that_a_person_decides() {
    let (_, problems) = tools_of(&Approvals(|| decided_on("list_shelves")));
    assert_eq!(problems, Vec::<String>::new());
    let (_, problems) = tools_of(&Approvals(print));
    let sentence = "the tool print_words approves something and does not say that a person decides";
    assert_eq!(problems, [sentence]);
}

/// Opens a door for whoever the headers name.
#[utoipa::path(
    post,
    path = "/v1/doors/{id}/open",
    operation_id = "openDoor",
    params(
        ("id" = String, Path),
        ("Authorization" = Option<String>, Header),
        ("X-Pinler-Workspace" = Option<String>, Header),
        ("X-Trace" = Option<String>, Header),
    )
)]
async fn open_door() {}

struct Doors;

impl Module for Doors {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("doors")
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(self.id(), "Doors", "Opens.", Version::new(0, 1, 0))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        let open = note("open_door").hints(ToolHints::writes());
        let policy = OperationPolicy::new(AccessRule::signed_in(), open);
        ModuleRouter::new().route(routes!(open_door), policy)
    }
}

#[test]
fn no_input_of_a_tool_stands_for_a_header_the_tool_server_writes() {
    let (tools, problems) = tools_of(&Doors);
    assert_eq!(
        problems,
        [
            "the note of open_door names header.Authorization: it is a header the tool server writes itself",
            "the note of open_door names header.X-Pinler-Workspace: it is a header the tool server writes itself",
        ]
    );
    let places = &tools[0].places;
    assert!(
        places
            .values()
            .any(|member| *member == Member::header("X-Trace"))
    );
    assert!(
        !places
            .values()
            .any(|member| *member == Member::header("Authorization"))
    );
}
