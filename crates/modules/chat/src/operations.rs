// SPDX-License-Identifier: Apache-2.0
//! The operations: their addresses, who may call them, and the tools agents get of them.
//!
//! A conversation belongs to the person who began it; nobody else in the workspace reads it. Every operation that does
//! not find one of theirs answers 404.

use std::convert::Infallible;
use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::header::{ACCEPT, CACHE_CONTROL};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse as _, Response};
use ever_pinler_auth::SignedIn;
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{
    ApiResult, Body, ModuleRouter, OperationPolicy, Paging, Path, Query, routes,
};
use ever_pinler_module_api::{AgentTools, AgentToolsSlot, ModuleContext, OfferedTool};
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote, ToolPolicy};
use ever_pinler_workspaces_api::KeyScope;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::model::{described, goes_to, model_of, no_model};
use crate::panel::{
    __path_chat_panel, __path_keep_chat_panel, NO_SCREEN, chat_panel, keep_chat_panel,
};
use crate::store;
use crate::tables::kinds::{Author, MessageState};
use crate::tables::{conversation, message};
use crate::turn::frames::{Frame, Frames};
use crate::turn::part::{Part, StepState};
use crate::turn::{Turn, WRITING_LEASE, given};
use crate::views::{
    ChatContext, ChatInput, ChatMessageInput, ChatMessageView, ChatSetupView, ChatStepDecision,
    ChatSummary, ChatTurnView, ChatView, LONGEST_TEXT,
};

/// The title of a conversation nobody named yet.
pub(crate) const UNNAMED: &str = "New chat";
const NO_CHAT: &str = "Chat was not found.";
const BUSY: &str = "An answer is being written. Stop it or wait for it.";
const NO_QUESTION: &str = "Write a question.";
const TOO_LONG: &str = "The question is too long.";
const NOTHING_AGAIN: &str = "There is no answer to write again.";
const NO_STEP: &str = "This step does not wait for an answer.";
const NOT_IN_DEMO: &str = "The demo does not ask a model. Open your own workspace to chat.";
/// The longest a title made of the first question is, in characters.
const TITLE_LENGTH: usize = 60;
/// The longest title a person gives, in characters.
const LONGEST_TITLE: usize = 120;
/// How long an agent waits for a whole answer.
const ANSWER_WAIT_SECONDS: u32 = 300;

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let people = AccessRule::signed_in().browser_too().viewers_too();
    let readers = people.clone().integration(KeyScope::Read.name());
    let writers = people.integration(KeyScope::Research.name());
    let asking = writers.clone().not_in_demo(NOT_IN_DEMO);
    // A step waits for the word of a person. The chat stands beside every page, so the app itself is where they say it.
    let answering = asking.clone().a_person_decides_at("/");
    // A program has no screen, so no key reaches where the chat stands.
    let screen = AccessRule::signed_in().browser_too().viewers_too();
    ModuleRouter::new()
        .route(
            routes!(chat_panel),
            OperationPolicy::new(screen.clone(), ToolPolicy::exempt(NO_SCREEN)),
        )
        .route(
            routes!(keep_chat_panel),
            OperationPolicy::new(screen, ToolPolicy::exempt(NO_SCREEN)),
        )
        .route(
            routes!(chat_setup),
            OperationPolicy::new(readers.clone(), setup_tool()),
        )
        .route(
            routes!(list_chats),
            OperationPolicy::new(readers.clone(), list_tool()),
        )
        .route(
            routes!(create_chat),
            OperationPolicy::new(writers.clone(), create_tool()),
        )
        .route(routes!(get_chat), OperationPolicy::new(readers, get_tool()))
        .route(
            routes!(delete_chat),
            OperationPolicy::new(writers.clone(), delete_tool()),
        )
        .route(
            routes!(send_message),
            OperationPolicy::new(asking, send_tool()),
        )
        .route(
            routes!(decide_step),
            OperationPolicy::new(answering, decide_tool()),
        )
        .route(
            routes!(stop_chat),
            OperationPolicy::new(writers, stop_tool()),
        )
}

fn setup_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_chat_setup"))
        .description("Read whether the chat of this workspace has a model to write with, where the text of a question goes, and how many tools the model may use for the caller.")
        .hints(ToolHints::reads())
}

fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_chats"))
        .description(
            "List the caller's own conversations with the chat, the one touched last first.",
        )
        .hints(ToolHints::reads())
}

fn create_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("create_chat"))
        .description("Begin a conversation with the chat, in a project or for the workspace. Without a title the first question names it.")
        .hints(hints.open_world(false))
        .trim(&["title"])
}

fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_chat"))
        .description("Read one conversation with its messages: the questions, and the answers with the steps the model took, their results and the pages they lead to.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "chatId")
}

fn delete_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    ToolNote::new(ToolName::from_static("delete_chat"))
        .description("Delete one conversation with all its messages. It cannot be brought back.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "chatId")
}

fn send_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("send_chat_message"))
        .description("Ask the chat a question and wait for its whole answer. The model works with the tools the caller may use; a step that may cost money waits, and the answer then has the state waiting until decide_chat_step says yes or no. With retry the last answer is written again.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "chatId")
        .wait_seconds(ANSWER_WAIT_SECONDS)
}

fn decide_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("decide_chat_step"))
        .description("Say yes or no to a step of the chat that waits because it may cost money or cannot be undone. Yes runs it; no skips it. When no step waits any more the answer goes on, and this waits for it.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "chatId")
        .rename(Member::path("step"), "stepId")
        .wait_seconds(ANSWER_WAIT_SECONDS)
}

fn stop_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("stop_chat"))
        .description("Stop the answer the chat is writing. What it wrote stays.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "chatId")
        .body(ToolBody::EmptyObject)
}

/// Whose a conversation is: the person, the key, the role or the run that calls.
pub(crate) fn owner_of(caller: &Principal) -> String {
    match &caller.caller {
        Caller::Account(person) | Caller::Visitor { person, .. } => format!("person:{}", person.id),
        Caller::IntegrationKey { id, .. } => format!("key:{id}"),
        Caller::LocalOwner => "owner".to_owned(),
        Caller::OperatorKey => "operator".to_owned(),
        Caller::DemoRole { id } => format!("demo:{id}"),
        Caller::PublicLink { .. } => "link".to_owned(),
        Caller::Assistant { run, .. } => format!("run:{run}"),
    }
}

fn no_chat() -> Problem {
    Problem::not_found(NO_CHAT)
}

/// The tools of the server that the model may use for this caller.
async fn offered_to(
    tools: Option<&Arc<dyn AgentTools>>,
    caller: &Principal,
    sent: &Parts,
) -> ApiResult<Vec<OfferedTool>> {
    let Some(tools) = tools else {
        return Ok(Vec::new());
    };
    Ok(given(tools.offered(caller, sent).await?))
}

/// What the chat can do here
#[utoipa::path(
    get,
    path = "/v1/chat/setup",
    operation_id = "getChatSetup",
    responses((status = 200, description = "Whether a model is connected, and how many tools it may use.", body = ChatSetupView))
)]
async fn chat_setup(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    sent: Parts,
) -> ApiResult<Json<ChatSetupView>> {
    let tools = AgentToolsSlot::of(&sent);
    let offered = offered_to(tools.as_ref(), &caller, &sent).await?;
    let model = model_of(&cx, &caller).await;
    let description = match &model {
        Some(model) => described(&cx, &caller, model).await,
        None => None,
    };
    let (model_name, goes) = description.map_or((None, None), |description| {
        (description.default_model, Some(goes_to(&description.data)))
    });
    Ok(Json(ChatSetupView {
        model: model.is_some(),
        model_name,
        goes_to: goes.map(str::to_owned),
        tools: offered.len(),
    }))
}

/// List your conversations
#[utoipa::path(
    get,
    path = "/v1/chats",
    operation_id = "listChats",
    params(Paging),
    responses((status = 200, description = "The caller's own conversations, the one touched last first.", body = Vec<ChatSummary>))
)]
async fn list_chats(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Query(page): Query<Paging>,
) -> ApiResult<Json<Vec<ChatSummary>>> {
    let txn = cx.txn(&caller.scope()).await?;
    let owner = owner_of(&caller.0);
    let rows = store::list(&txn, &owner, (page.limit(), page.offset())).await?;
    txn.commit().await?;
    let now = cx.now();
    Ok(Json(
        rows.iter().map(|row| ChatSummary::of(row, now)).collect(),
    ))
}

/// Begin a conversation
#[utoipa::path(
    post,
    path = "/v1/chats",
    operation_id = "createChat",
    request_body = ChatInput,
    responses((status = 201, description = "The conversation, without messages.", body = ChatView))
)]
async fn create_chat(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Body(input): Body<ChatInput>,
) -> ApiResult<(StatusCode, Json<ChatView>)> {
    let title = input.title.map(|title| cut(title.trim(), LONGEST_TITLE));
    let title = title.filter(|title| !title.is_empty());
    let now = cx.now();
    let row = conversation::Model {
        id: cx.ids().next(),
        workspace_id: caller.0.workspace.id.uuid(),
        owner: owner_of(&caller.0),
        title: title.unwrap_or_else(|| UNNAMED.to_owned()),
        project_id: input.project_id,
        created_at: now,
        updated_at: now,
        writing_until: None,
        stop_asked_at: None,
    };
    let txn = cx.txn(&caller.scope()).await?;
    let made = store::add(&txn, row).await?;
    txn.commit().await?;
    Ok((StatusCode::CREATED, Json(ChatView::of(&made, &[], now))))
}

/// Read one conversation
#[utoipa::path(
    get,
    path = "/v1/chats/{id}",
    operation_id = "getChat",
    params(("id" = Uuid, Path, description = "The conversation.")),
    responses((status = 200, description = "The conversation with its messages, the oldest first.", body = ChatView))
)]
async fn get_chat(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ChatView>> {
    let txn = cx.txn(&caller.scope()).await?;
    let owner = owner_of(&caller.0);
    let row = store::find(&txn, &owner, id).await?.ok_or_else(no_chat)?;
    let messages = store::messages(&txn, id).await?;
    txn.commit().await?;
    Ok(Json(ChatView::of(&row, &messages, cx.now())))
}

/// Delete one conversation
#[utoipa::path(
    delete,
    path = "/v1/chats/{id}",
    operation_id = "deleteChat",
    params(("id" = Uuid, Path, description = "The conversation.")),
    responses((status = 204, description = "It is gone, with its messages."))
)]
async fn delete_chat(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let txn = cx.txn(&caller.scope()).await?;
    let erased = store::erase(&txn, &owner_of(&caller.0), id).await?;
    txn.commit().await?;
    if !erased {
        return Err(no_chat().into());
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Stop the answer being written
#[utoipa::path(
    post,
    path = "/v1/chats/{id}/stop",
    operation_id = "stopChat",
    params(("id" = Uuid, Path, description = "The conversation.")),
    responses(
        (status = 202, description = "The answer stops at its next word; what it wrote stays."),
        (status = 204, description = "No answer was being written."),
    )
)]
async fn stop_chat(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let txn = cx.txn(&caller.scope()).await?;
    let owner = owner_of(&caller.0);
    store::find(&txn, &owner, id).await?.ok_or_else(no_chat)?;
    let asked = store::ask_to_stop(&txn, &owner, (id, cx.now())).await?;
    txn.commit().await?;
    if asked {
        return Ok(StatusCode::ACCEPTED);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// What a person asked for.
enum Asked {
    Question {
        text: String,
        context: Option<Value>,
    },
    Again,
}

fn asked_of(input: ChatMessageInput) -> Result<Asked, Problem> {
    if input.retry {
        return Ok(Asked::Again);
    }
    let text = input.text.map(|text| text.trim().to_owned());
    let text = text
        .filter(|text| !text.is_empty())
        .ok_or_else(|| Problem::bad_request(NO_QUESTION))?;
    if text.chars().count() > LONGEST_TEXT {
        return Err(Problem::new(413, "question_too_long", TOO_LONG));
    }
    let context = input.context.map(ChatContext::cut);
    let context = context.and_then(|context| serde_json::to_value(context).ok());
    Ok(Asked::Question { text, context })
}

/// Ask a question
///
/// With `Accept: text/event-stream` the answer comes as it is written, in the events `message`, `delta`, `step`,
/// `error` and `done`; otherwise the call waits and answers with the messages of the turn. The answer is written to the
/// end and kept even when nobody reads it any more.
#[utoipa::path(
    post,
    path = "/v1/chats/{id}/messages",
    operation_id = "sendChatMessage",
    params(("id" = Uuid, Path, description = "The conversation.")),
    request_body = ChatMessageInput,
    responses((status = 200, description = "The question and the answer.", content(
        (ChatTurnView = "application/json"),
        (String = "text/event-stream"),
    )))
)]
async fn send_message(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    sent: Parts,
    Body(input): Body<ChatMessageInput>,
) -> ApiResult<Response> {
    let asked = asked_of(input)?;
    let model = model_of(&cx, &caller).await.ok_or_else(no_model)?;
    let tools = AgentToolsSlot::of(&sent);
    let offered = offered_to(tools.as_ref(), &caller, &sent).await?;
    let txn = cx.txn(&TenantScope::of(&caller)).await?;
    let owner = owner_of(&caller);
    let conversation = store::find(&txn, &owner, id).await?.ok_or_else(no_chat)?;
    let now = cx.now();
    if !store::take_writing(&txn, id, (now, now + WRITING_LEASE)).await? {
        return Err(busy().into());
    }
    let mut earlier = store::messages(&txn, id).await?;
    let question = match asked {
        Asked::Question { text, context } => {
            let row = person_message(&cx, (&conversation, &earlier), text, context);
            if earlier.is_empty() && conversation.title == UNNAMED {
                store::rename(&txn, id, &title_of(&row.text)).await?;
            }
            let row = store::add_message(&txn, row).await?;
            earlier.push(row.clone());
            Some(row)
        }
        Asked::Again => {
            let last = earlier.pop();
            let Some(last) = last.filter(|last| last.author == Author::Assistant) else {
                return Err(Problem::conflict("nothing_again", NOTHING_AGAIN).into());
            };
            store::erase_message(&txn, last.id).await?;
            None
        }
    };
    let answer = answer_message(&cx, &conversation, earlier.len());
    let answer = store::add_message(&txn, answer).await?;
    txn.commit().await?;
    let (frames, receiver) = Frames::channel();
    let mut wrote: Vec<Uuid> = question.iter().map(|row| row.id).collect();
    if let Some(question) = &question {
        frames
            .send(Frame::Message(ChatMessageView::of(question)))
            .await;
    }
    frames
        .send(Frame::Message(ChatMessageView::of(&answer)))
        .await;
    wrote.push(answer.id);
    let turn = Turn {
        cx: cx.clone(),
        caller: caller.clone(),
        sent: sent.clone(),
        model,
        tools,
        offered,
        conversation,
        earlier,
        answer,
        frames,
    };
    let running = tokio::spawn(turn.run());
    answered((&cx, &caller, &sent), running, receiver, (id, wrote)).await
}

/// Say yes or no to a step that waits
///
/// Answers as `sendChatMessage` does: when no other step waits, the answer goes on.
#[utoipa::path(
    post,
    path = "/v1/chats/{id}/steps/{step}",
    operation_id = "decideChatStep",
    params(
        ("id" = Uuid, Path, description = "The conversation."),
        ("step" = Uuid, Path, description = "The step that waits."),
    ),
    request_body = ChatStepDecision,
    responses((status = 200, description = "The answer, going on or still waiting.", content(
        (ChatTurnView = "application/json"),
        (String = "text/event-stream"),
    )))
)]
async fn decide_step(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, step)): Path<(Uuid, Uuid)>,
    sent: Parts,
    Body(decision): Body<ChatStepDecision>,
) -> ApiResult<Response> {
    let model = model_of(&cx, &caller).await.ok_or_else(no_model)?;
    let tools = AgentToolsSlot::of(&sent);
    let offered = offered_to(tools.as_ref(), &caller, &sent).await?;
    let txn = cx.txn(&TenantScope::of(&caller)).await?;
    let conversation = store::find(&txn, &owner_of(&caller), id).await?;
    let conversation = conversation.ok_or_else(no_chat)?;
    let now = cx.now();
    if !store::take_writing(&txn, id, (now, now + WRITING_LEASE)).await? {
        return Err(busy().into());
    }
    let mut earlier = store::messages(&txn, id).await?;
    let answer = earlier.pop().filter(|last| waits_on(last, step));
    let answer = answer.ok_or_else(|| Problem::conflict("step_not_waiting", NO_STEP))?;
    txn.commit().await?;
    let (frames, receiver) = Frames::channel();
    let turn = Turn {
        cx: cx.clone(),
        caller: caller.clone(),
        sent: sent.clone(),
        model,
        tools,
        offered,
        conversation,
        earlier,
        answer: answer.clone(),
        frames,
    };
    let running = tokio::spawn(turn.decide(step, decision.run));
    answered(
        (&cx, &caller, &sent),
        running,
        receiver,
        (id, vec![answer.id]),
    )
    .await
}

/// Whether the last message is an answer whose step of this id waits.
fn waits_on(last: &message::Model, step: Uuid) -> bool {
    if last.author != Author::Assistant || last.state != MessageState::Waiting {
        return false;
    }
    let parts: Vec<Part> = serde_json::from_value(last.parts.clone()).unwrap_or_default();
    parts.iter().any(
        |part| matches!(part, Part::Step(one) if one.id == step && one.state == StepState::Waiting),
    )
}

fn busy() -> Problem {
    Problem::conflict("answer_being_written", BUSY)
}

fn person_message(
    cx: &ModuleContext,
    (conversation, earlier): (&conversation::Model, &[message::Model]),
    text: String,
    context: Option<Value>,
) -> message::Model {
    message::Model {
        id: cx.ids().next(),
        workspace_id: conversation.workspace_id,
        conversation_id: conversation.id,
        position: position_after(earlier.len()),
        author: Author::Person,
        text,
        parts: json!([]),
        context,
        state: MessageState::Done,
        failure: None,
        input_tokens: None,
        output_tokens: None,
        created_at: cx.now(),
    }
}

fn answer_message(
    cx: &ModuleContext,
    conversation: &conversation::Model,
    count: usize,
) -> message::Model {
    message::Model {
        id: cx.ids().next(),
        workspace_id: conversation.workspace_id,
        conversation_id: conversation.id,
        position: position_after(count),
        author: Author::Assistant,
        text: String::new(),
        parts: json!([]),
        context: None,
        state: MessageState::Writing,
        failure: None,
        input_tokens: None,
        output_tokens: None,
        created_at: cx.now(),
    }
}

/// The place of the message after `count` others.
fn position_after(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// The first characters of a text.
fn cut(text: &str, longest: usize) -> String {
    text.chars().take(longest).collect()
}

/// The first line of the first question, cut to a title.
fn title_of(text: &str) -> String {
    let line = text.lines().next().unwrap_or(text).trim();
    let title = cut(line, TITLE_LENGTH);
    if title.is_empty() {
        return UNNAMED.to_owned();
    }
    title
}

/// Whether the caller reads the answer as it is written.
fn streams(sent: &Parts) -> bool {
    let accept = sent
        .headers
        .get(ACCEPT)
        .and_then(|value| value.to_str().ok());
    accept.is_some_and(|accept| accept.contains("text/event-stream"))
}

/// The stream of the turn, or, for a caller that does not read streams, the messages it wrote once it ended.
async fn answered(
    (cx, caller, sent): (&ModuleContext, &Principal, &Parts),
    running: tokio::task::JoinHandle<()>,
    receiver: mpsc::Receiver<Frame>,
    (id, wrote): (Uuid, Vec<Uuid>),
) -> ApiResult<Response> {
    if streams(sent) {
        return Ok(stream_of(receiver));
    }
    drop(receiver);
    if let Err(stopped) = running.await {
        tracing::error!(error = %stopped, "an answer of the chat stopped");
    }
    let txn = cx.txn(&TenantScope::of(caller)).await?;
    let messages = store::messages(&txn, id).await?;
    txn.commit().await?;
    let mine = messages.iter().filter(|row| wrote.contains(&row.id));
    let messages = mine.map(ChatMessageView::of).collect();
    Ok(Json(ChatTurnView { messages }).into_response())
}

fn stream_of(receiver: mpsc::Receiver<Frame>) -> Response {
    let events = futures_util::stream::unfold(receiver, |mut receiver| async move {
        let frame = receiver.recv().await?;
        let (name, data) = frame.event();
        let event = Event::default().event(name).data(data.to_string());
        Some((Ok::<Event, Infallible>(event), receiver))
    });
    let mut response = Sse::new(events)
        .keep_alive(KeepAlive::default())
        .into_response();
    let headers = response.headers_mut();
    headers.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("no-store, no-transform"),
    );
    headers.insert("x-accel-buffering", HeaderValue::from_static("no"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_line_of_a_question_names_a_conversation() {
        assert_eq!(
            title_of("Which pages lost clicks?\nAnd why?"),
            "Which pages lost clicks?"
        );
        assert_eq!(title_of(&"a".repeat(80)).chars().count(), TITLE_LENGTH);
        assert_eq!(title_of("   "), UNNAMED);
    }

    #[test]
    fn a_question_is_written_and_not_too_long() {
        let empty = ChatMessageInput {
            text: Some("  ".to_owned()),
            ..ChatMessageInput::default()
        };
        assert_eq!(
            asked_of(empty).err().map(|problem| problem.status),
            Some(400)
        );
        let long = ChatMessageInput {
            text: Some("a".repeat(LONGEST_TEXT + 1)),
            ..ChatMessageInput::default()
        };
        assert_eq!(
            asked_of(long).err().map(|problem| problem.status),
            Some(413)
        );
        let again = ChatMessageInput {
            retry: true,
            ..ChatMessageInput::default()
        };
        assert!(matches!(asked_of(again), Ok(Asked::Again)));
    }
}
