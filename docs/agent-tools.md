# Agent tools: how a module writes a note

Every operation of the API is an agent tool or says why it is none. The tool server holds no code of its own for a tool:
it reads the **tool note** that the module writes beside the operation, in the `OperationPolicy` of its router. This page
says how to write a note, shows one worked example for each way a note maps the input of a tool onto the request, and
says how the contract of the tools changes.

The old tool server had 243 tools. Agents, skill files and saved prompts call them by name, so each one comes back with
its name, its description, its marks, the input it took and the request it sent. They are recorded in `contracts/tools/`
and `tests/golden/tools/`, and two programs hold every note to that record.

| What | Where |
|---|---|
| The note, its builder and its JSON form | `crates/plugin-api/src/tool.rs` |
| How a note and its operation become a tool | `crates/module-api/src/tools.rs` |
| One recorded entry per old tool: operation id, name, description, input schema, marks | `contracts/tools/schemas/<name>.json` |
| The names: `present` are built, `to_come` are not yet | `contracts/tools/names.json` |
| Operations that are no tool, with their reasons | `contracts/tools/exemptions.json` |
| What the old tool sent for each recorded input | `tests/golden/tools/requests.jsonl` |
| The check that runs with the guards | `tools/check-tool-contract.mjs` |
| The report, tool by tool | `tools/tool-report.mjs` |

## Porting a tool, step by step

1. Open `contracts/tools/schemas/<name>.json`. Its `operationId` is the operation the note goes on.
2. Give the note the name, and the `description` of the entry byte for byte: agents read it, and eight descriptions warn
   that a call costs money or tokens. Without `.description(..)` the tool reads the summary and description of the
   operation.
3. Give it the marks of `annotations`: `readOnlyHint` is `read_only`, `destructiveHint` is `destructive`, `idempotentHint`
   is `idempotent`, `openWorldHint` is `open_world`. A mark the entry does not have stays absent: start from
   `ToolHints::reads()` or `ToolHints::writes()`, which set only `read_only`, and add the others the entry has. Without
   `.hints(..)` the marks come from the method: `read_only` for a GET, `read_only: false` and `destructive` for a DELETE,
   `read_only: false` for the others.
4. Map the input, with the examples below.
5. Run `just openapi`, which writes the document and moves the name from `to_come` to `present`, then
   `node tools/tool-report.mjs --tool <name>` and `node tools/check-tool-contract.mjs`.

## What the API document carries

The note is written into the document as `x-pinler-tool`. For the first example below:

```json note get_project
{
  "name": "get_project",
  "description": "Read one project with its domain, market and language.",
  "hints": { "read_only": true },
  "input": { "rename": { "path.id": "projectId" } },
  "refusal": "api"
}
```

A value of the request is named by its place and its name: `path.id`, `query.q`, `header.Idempotency-Key`, `body.values`,
and `body.` for a body that is one value.

## Worked examples

Each example is a recorded tool. Its note, beside an operation written the way a module declares it, gives back every
call of the record: `tools/tool-report.test.mjs` runs them, and its test of this page checks that the notes here are the
ones that run, with the description and the marks of the record, and that each call shown is the recorded one.

### A path value under another name

The operation names its value `id`; agents send `projectId`, as in 216 tools of the old server.

```rust note get_project
ToolNote::new(ToolName::from_static("get_project"))
    .description("Read one project with its domain, market and language.")
    .hints(ToolHints::reads())
    .rename(Member::path("id"), "projectId")
```

```json call get_project required
{ "input": { "projectId": "807d0de8-1e32-4e46-8f0b-06e3e58b4052" },
  "request": { "method": "GET", "path": "/v1/projects/807d0de8-1e32-4e46-8f0b-06e3e58b4052",
    "headers": { "content-type": "application/json" }, "waitSeconds": 15 } }
```

### A query value under another name

`query` and `words` go out as `q`, `destinationId` as `id`, `runId` as `run`.

```rust note get_transcript_option
ToolNote::new(ToolName::from_static("get_transcript_option"))
    .description("Read the video a finished video reading holds, before planning an article about it. Start the reading with run_research, the transcript capability of a provider that has it and the video address, then follow it with get_run until it completes; what the video says is in the observations of that run. When excludedCompetitor is set, the video names a competitor the person excluded: never plan it. A headlineId means the video is already planned.")
    .hints(ToolHints::reads())
    .rename(Member::path("id"), "projectId")
    .rename(Member::query("run"), "runId")
```

```json call get_transcript_option required
{ "input": { "projectId": "e582fb93-b06a-4c59-8c82-786f4ec8bfa9", "runId": "f58d1853-5303-4603-8d7c-f7aedeac31ba" },
  "request": { "method": "GET", "path": "/v1/projects/e582fb93-b06a-4c59-8c82-786f4ec8bfa9/content/transcript-options?run=f58d1853-5303-4603-8d7c-f7aedeac31ba",
    "headers": { "content-type": "application/json" }, "waitSeconds": 15 } }
```

### A body member under another name, and a trimmed text

`runId` goes out as the body member `run`. The old tool trimmed `headline` before it checked its length, and sent `brief`
as it came: `.trim(..)` lists the texts to trim, `checks[].name` for a member of every entry of a list.

```rust note add_sourced_headline
ToolNote::new(ToolName::from_static("add_sourced_headline"))
    .description("Plan an article about one story of a finished news search, or about the video of a finished video reading. The headline goes to the writing queue with the story or video as its source. When it is written, the writer reads the story page and must link it, or reads what the video says and must show the video. Give the url exactly as list_news_options or get_transcript_option returned it. The headline defaults to the story or video title.")
    .hints(ToolHints::writes().destructive(false).idempotent(false).open_world(false))
    .rename(Member::path("id"), "projectId")
    .rename(Member::body("run"), "runId")
    .trim(&["headline"])
```

```json call add_sourced_headline everything
{ "input": { "projectId": "8cab7785-6417-4b14-8b80-48f23895cb1d", "runId": "960e8d89-eeb2-469e-8441-7037d9d6792f",
    "url": "https://example.com/page?a=1", "headline": " headline & ä ", "brief": " brief & ä " },
  "request": { "method": "POST", "path": "/v1/projects/8cab7785-6417-4b14-8b80-48f23895cb1d/content/sourced-headlines",
    "headers": { "content-type": "application/json" },
    "body": "{\"run\":\"960e8d89-eeb2-469e-8441-7037d9d6792f\",\"url\":\"https://example.com/page?a=1\",\"headline\":\"headline & ä\",\"brief\":\" brief & ä \"}",
    "waitSeconds": 15 } }
```

### An input sent as a header

`requestKey` becomes the `Idempotency-Key` header in `run_research`, `run_watch`, `create_saved_view` and
`prepare_submission`, so a repeated call with the same key returns the same id. A header value loses the spaces at its
ends.

```rust note run_research
ToolNote::new(ToolName::from_static("run_research"))
    .description("Queue a research operation. External suppliers can incur usage charges. Reuse a request key for the same action.")
    .hints(ToolHints::writes().destructive(false).idempotent(true))
    .rename(Member::path("id"), "projectId")
    .rename(Member::header("Idempotency-Key"), "requestKey")
```

```json call run_research required
{ "input": { "projectId": "278326fe-0d86-4507-83da-a7bf22d07e8f", "providerId": " providerId & ä ",
    "capability": " capability & ä ", "input": {}, "requestKey": " requestKey & ä " },
  "request": { "method": "POST", "path": "/v1/projects/278326fe-0d86-4507-83da-a7bf22d07e8f/runs",
    "headers": { "content-type": "application/json", "idempotency-key": "requestKey & ä" },
    "body": "{\"providerId\":\" providerId & ä \",\"capability\":\" capability & ä \",\"input\":{}}", "waitSeconds": 15 } }
```

### A value the tool always adds

`origin: agent` in five tools, `route: agent` in `record_submission_result`, `dataset: answer-citation-evidence` in
`approve_agency_source`. A constant is never offered to the agent and goes out after the other members.

```rust note record_outreach_reply
ToolNote::new(ToolName::from_static("record_outreach_reply"))
    .description("Paste a reply the other side sent, as it came. Pinler reads it with fixed rules: a price or fee, a paid placement, a link back or a guest post moves the thread to needs-you, and the person answers it themselves. Any other reply moves it to replied.")
    .hints(ToolHints::writes().destructive(false).idempotent(false).open_world(false))
    .rename(Member::path("id"), "projectId")
    .constant(Member::body("origin"), "agent")
```

```json call record_outreach_reply required
{ "input": { "projectId": "574480e1-d343-4bd8-8f85-fcd15a089d1d", "threadId": "743ae94c-dca1-4686-84c6-1a7e92c849f1", "text": " text & ä " },
  "request": { "method": "POST", "path": "/v1/projects/574480e1-d343-4bd8-8f85-fcd15a089d1d/outreach/743ae94c-dca1-4686-84c6-1a7e92c849f1/replies",
    "headers": { "content-type": "application/json" }, "body": "{\"text\":\" text & ä \",\"origin\":\"agent\"}", "waitSeconds": 15 } }
```

### A value the note fills when the agent gives none

`days` 30 in `get_dashboard`; `limit` 50 and `offset` 0 in `list_estimates`, `list_agency_reports`, `get_agency_coverage`,
`list_reports`, `list_schedules`, `list_agency_sources` and `list_agency_approvals`. The old tools filled these without a
default in their schema, so the derived schema shows a default the record does not have: the report counts that
difference as explained by the note.

```rust note get_dashboard
ToolNote::new(ToolName::from_static("get_dashboard"))
    .description("Read rank, citation and mention coverage for the project window, and the authority of the project site from its latest backlink measurement (the supplier's domain rank with its scale, and referring domains).")
    .hints(ToolHints::reads())
    .rename(Member::path("id"), "projectId")
    .default("days", 30)
```

```json call get_dashboard required
{ "input": { "projectId": "ec7273d2-e1fe-4607-8c59-75481e910a11" },
  "request": { "method": "GET", "path": "/v1/projects/ec7273d2-e1fe-4607-8c59-75481e910a11/dashboard?days=30",
    "headers": { "content-type": "application/json" }, "waitSeconds": 15 } }
```

### A default of the schema

`list_research_alerts` shows `limit` 25 and `offset` 0 in its schema. The operation declares the same defaults, so the
note needs nothing more than the project.

```rust note list_research_alerts
ToolNote::new(ToolName::from_static("list_research_alerts"))
    .description("Read the project inbox, delivery state and evidence run identifiers.")
    .hints(ToolHints::reads())
    .rename(Member::path("id"), "projectId")
```

```json call list_research_alerts required
{ "input": { "projectId": "f3505415-298a-4748-87fd-4584c91cd586" },
  "request": { "method": "GET", "path": "/v1/projects/f3505415-298a-4748-87fd-4584c91cd586/alerts?limit=25&offset=0",
    "headers": { "content-type": "application/json" }, "waitSeconds": 15 } }
```

### An empty object as the body

An action that takes no input sends `{}`.

```rust note check_site_ownership
ToolNote::new(ToolName::from_static("check_site_ownership"))
    .description("Look for the TXT record and the meta tag again, once the person says they added one. The answer says whether ownership is proven, by which, or what is missing. A record or tag taken away ends the proof at the next check.")
    .hints(ToolHints::writes().destructive(false).idempotent(true).open_world(true))
    .rename(Member::path("id"), "projectId")
    .body(ToolBody::EmptyObject)
```

```json call check_site_ownership required
{ "input": { "projectId": "270179f5-72d6-449b-8d74-561cb2ee259c" },
  "request": { "method": "POST", "path": "/v1/projects/270179f5-72d6-449b-8d74-561cb2ee259c/ownership/check",
    "headers": { "content-type": "application/json" }, "body": "{}", "waitSeconds": 15 } }
```

### A query value on a DELETE

`revision` in `remove_article_tool` and `remove_article_cover`. The operation declares it as a query parameter; the
note maps nothing.

```rust note remove_article_tool
ToolNote::new(ToolName::from_static("remove_article_tool"))
    .description("Remove the mini-tool of an article. Give the revision you read. Removing it is a new version, so the person approves the article again.")
    .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
    .rename(Member::path("id"), "projectId")
```

```json call remove_article_tool required
{ "input": { "projectId": "baafd261-547b-4397-88da-0903bd382c65", "articleId": "ebcea689-cf07-4e5d-804e-6cfb14bb39ff", "revision": 2 },
  "request": { "method": "DELETE", "path": "/v1/projects/baafd261-547b-4397-88da-0903bd382c65/content/articles/ebcea689-cf07-4e5d-804e-6cfb14bb39ff/tool?revision=2",
    "headers": { "content-type": "application/json" }, "waitSeconds": 15 } }
```

### Values of the operation the tool does not offer

The list of projects pages over `limit` and `offset`; the old tool offered neither. `.hide(..)` keeps them out of the
tool. A member the agent sends anyway is dropped, here `not_known`.

```rust note list_projects
ToolNote::new(ToolName::from_static("list_projects"))
    .description("List accessible research projects.")
    .hints(ToolHints::reads())
    .hide(Member::query("limit"))
    .hide(Member::query("offset"))
```

```json call list_projects unknown
{ "input": { "not_known": "x" },
  "request": { "method": "GET", "path": "/v1/projects", "headers": { "content-type": "application/json" }, "waitSeconds": 15 } }
```

### Inputs that differ on purpose

The API puts in `US` and `en` when nothing is sent, and its schema says so; the old tool sent nothing and said nothing.
Each such input goes under `.differs(..)` with its reason, and the report counts it apart. A difference with no reason
fails the check, and so does a reason for a difference that is not there.

```rust note create_project
ToolNote::new(ToolName::from_static("create_project"))
    .description("Create a research project for a domain. Market defaults to US and language to en.")
    .hints(ToolHints::writes().destructive(false).idempotent(false).open_world(false))
    .trim(&["name", "domain"])
    .differs("market", "The API takes US when nothing is sent; the tool sends nothing.")
    .differs("language", "The API takes en when nothing is sent; the tool sends nothing.")
```

```json call create_project required
{ "input": { "name": " name & ä ", "domain": " domain & ä " },
  "request": { "method": "POST", "path": "/v1/projects", "headers": { "content-type": "application/json" },
    "body": "{\"name\":\"name & ä\",\"domain\":\"domain & ä\"}", "waitSeconds": 15 } }
```

### A handler

Two tools need code of their own: `update_provider_settings` reads the settings first when values are given and refuses
secret fields before any write, and `connect_provider`, which has no operation of its own, answers with the link to the
page where a person enters the secret. The module declares a handler in
`tool_handlers()`; `.handler(HandlerTurn::Before)` runs it before the call, `HandlerTurn::Instead` in its place. The
report leaves the calls of such a tool to the tests of its handler.

```rust note update_provider_settings
ToolNote::new(ToolName::from_static("update_provider_settings"))
    .description("Enable or disable a provider, or set its non-secret values such as the selected reporting property. A null value clears it. Secret fields are refused: use connect_provider.")
    .hints(ToolHints::writes().destructive(false).idempotent(true).open_world(false))
    .rename(Member::path("id"), "providerId")
    .rename(Member::body("credentials"), "values")
    .handler(HandlerTurn::Before)
```

### A decision of a person

Some calls stand for the word of a person: an approval, a public link, the record that something was sent. The chat lets
a model work with a person's own rights, so such a tool says `.a_person_decides(..)`. The chat then waits for their yes,
whatever the marks say, and shows what the yes does:

```rust
ToolNote::new(ToolName::from_static("approve_press_release"))
    .hints(ToolHints::writes().destructive(false).idempotent(true).open_world(false))
    .rename(Member::path("id"), "projectId")
    .a_person_decides(
        Decision::new("Approves this press release exactly as it stands here. Approving sends nothing.")
            .read_by(ToolName::from_static("get_press_release"))
            .shows("Headline", "headline")
            .shows("Quotes", "quotes[].text")
            .version("contentHash"),
    )
```

- The rule of the operation says the same to the guard, with the page where the person decides: `.approves(page)` where it
  records a yes, `.a_person_decides_at(page)` everywhere else. The chat asks its person, but an assistant that works
  while nobody sits there has nobody to ask, so the guard refuses it. The server does not start without the page.
- A new tool is closed to every run that works while nobody sits there. To open one, add its name to
  `crates/http/src/unattended.txt`, whose head says what such a tool has to keep: it stands in a project, decides nothing
  for a person, and only reads or names its way back with `.undone_by(..)`.
- The words say what a yes does, to the person who gives it. They stand in the module, never in what the model wrote.
  `.a_person_decides("..")` with a text alone is enough only for a tool without an input.
- `.read_by(..)` names a tool of the same module that reads what is decided, from inputs the deciding tool takes too.
- `.shows(label, path)` names a value of that answer, or of the input of the call after `input.`. `fields[]` goes into
  every entry of a list, `targets[state=proposed]` into those whose member has that text. Show everything a yes covers,
  with the name of the record: a step that could show no more than an id is refused, with the link to its page.
- `.version(member)` names the hash of the version, which the input and the answer both carry. Only the version that was
  read can be approved, so a text beyond the shown values cannot differ unseen.
- The chat reads the values when the step begins to wait and once more at the yes. When they are no longer the same,
  nothing runs and the model is told to ask again. When they cannot be read, nobody is asked.
- Outside agents see nothing of it: the list of tools carries the marks as before. Do not change `open_world` or
  `destructive` to make a tool wait.

A tool whose name begins with `approve_`, `publish_`, `send_`, `submit_`, `enable_`, `unblock_`, `lift_` or `allow_` has
to wait for a yes, by this mark or for another reason such as its price. A test over the whole server (`crates/api/tests/document.rs`) holds the few
exceptions, each with its reason.

### After a text from outside

A page, a mail or a review can hold a sentence that is meant for a model. So once the answer of a tool that may hold such
a text stands in a conversation, every tool that changes something waits for the person, for the rest of it. Before that
nothing changes for them. Two notes belong to this:

```rust
ToolNote::new(ToolName::from_static("update_pitch"))
    .hints(ToolHints::writes().destructive(false).idempotent(true).open_world(false))
    .changes(
        Decision::new("Changes this pitch.")
            .read_by(ToolName::from_static("get_pitch"))
            .shows("Site", "prospect.host"),
    )

ToolNote::new(ToolName::from_static("get_usage")).hints(ToolHints::reads()).no_outside_text()
```

- `.no_outside_text()` says that no answer of the tool ever holds a text of somebody outside. A tool that does not say
  counts as one that does. The name of a company, a directory or a file, the title of a page, a mention, a quote and a
  line somebody pasted come from outside. When in doubt leave the note away: the person is asked once more, no harm done.
- `.changes(..)` names the record a change is about, in the words of `.a_person_decides(..)`. It makes nobody wait by
  itself. The chat shows that record and every value of the call, so a tool that makes something new needs no note.
  `[id=input.promptId]` in a path chooses the entry of a list that the call names, also when the call names several.
- An id says nothing to a person. A call with an id that nothing reads is refused after a text from outside, with the
  link to its page. `crates/api/tests/notes.rs` finds a tool with such an id, a path its reading tool does not answer and
  a `.no_outside_text()` beside a member that holds words from outside.

A tool that opens an address (`open_world`) opens at once only one that the person wrote or that an answer of a tool held
as a whole value. For any other the person sees the whole address first, in every conversation.

### Taking it back

A person can take back what a tool made for them only when its note says how:

```rust
ToolNote::new(ToolName::from_static("create_schedule")).undone_by(
    Undo::by(ToolName::from_static("update_schedule"))
        .answer("scheduleId", "id")
        .fixed("enabled", false),
)
```

- `Undo::by(..)` names a tool of the same module that changes something. An input of the same name, such as the project,
  comes from the call that is taken back.
- **When that tool takes something away** (it deletes, archives, ends or turns off), every id but the project needs
  `.answer(..)`, or the server does not start and names the tool. Without it the undo of a copy would take the original away,
  because the call was given the id of the original. A tool counts as one that takes something away unless its first word is
  in `TAKES_NOTHING_AWAY` (`crates/module-api/src/tools.rs`), such as `restore` or `rename`. It also counts when its mark
  says `destructive` or when it gets a fixed value such as `enabled: false`. Two calls with the same address below a record,
  such as the link of a report that is made and revoked, need nothing more. Nor does an id in the body of a `PATCH` or `PUT`
  to one record: it is a detail, such as the persona of a prompt.
- `.answer(input, member)` takes a member of the answer, such as the id of what was made. `.fixed(input, value)` is always
  the same. The server does not start when an input comes from nowhere or the answer lacks the member.
- Only a tool that brings back what stood there before counts. A tool that changes a record and keeps nothing of the old
  one has no such note. `crates/api/tests/notes.rs` lists every tool without one under its reason, so a new tool says
  either of the two.

### A change only a person makes

A few changes are not for an agent at all, with or without a yes in the chat, such as taking back the no of somebody
who was written to. The operation takes `InPerson` (`crates/auth/src/lib.rs`) beside `SignedIn` and refuses the change
when it is false, with a sentence that says whom to ask. It is false for every call of a tool, also when the chat makes
it with the session of the person, and for a program with a key. It is true for a person with a session and for a page
of the app. The tool keeps its other uses, so its note says nothing about it.

## How the input becomes a request

The report makes the request in this order, the order of the old tool server, and the new tool server follows it:

1. Members the recorded schema does not know are dropped, at every level, except in an object that takes any member
   (`additionalProperties`).
2. The texts of `.trim(..)` are trimmed.
3. Defaults of the schema are filled in, then those of `.default(..)`.
4. Each value goes to its place, in the order of the recorded schema, the constants last. Path values are not encoded,
   the query is written as `URLSearchParams` writes it, and an empty query leaves no `?` (the old server left one in
   seven tools; the report reads both as the same address).
5. Every call sends `content-type: application/json`; `idempotency-key` when the note maps one.
6. The body is the members (`ToolBody::Members`, the default when the operation has a body), `{}`
   (`ToolBody::EmptyObject`), or nothing (`ToolBody::None`, the default without one). The wait is 15 seconds unless
   `.wait_seconds(..)` says otherwise; twelve tools, the free checks such as `check_robots_txt` among them, wait 100.

## An operation that is no tool

```rust
ToolPolicy::exempt("An agent gets the list of tools from its own protocol.")
```

The reason must stand, word for word, under the operation id in `contracts/tools/exemptions.json`, the one list of
exemptions. It started with the 41 of the old server; a new one is added in the same pull request as its operation, where
a reviewer sees it. An operation that was a tool in the record can never be exempt.

## How the contract changes

`node tools/check-tool-contract.mjs` runs with the guards, so `just verify` and every pull request run it. It refuses:

- an operation with neither a note nor an exemption of the list, or an exemption with another reason;
- a recorded tool that is no tool of the document and not in `to_come`. `to_come` only shrinks: a name leaves it when its
  operation is built, and a name added to it is refused, compared with the commit where the branch left `develop`;
- a recorded tool on another operation, with another description or other marks;
- a recorded entry that takes something away from what an agent could send: an input, an enum word, a shape, a type, a
  default, a mark, a bound made tighter, an optional input made required. A new optional input, a looser bound or a new
  enum word passes. A new description passes and is printed, since agents read it;
- a difference the report finds and the note does not explain.

`node tools/tool-report.mjs` prints the whole report; `--tool <name>` prints one tool with every difference, `--document`
reads another document. The texts of the operation's inputs are listed apart and never fail. The record is only what
these two programs compare with: the server gives an agent the schema of the operation, so a new input works as soon as
the operation takes it, and `.differs(..)` says why the old tool did not have it.
