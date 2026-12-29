# Writing a module

A **module** owns one capability of Pinler from end to end: its tables, its operations, its jobs, its events, its agent
tools and its web pages. It can be switched off for a deployment or for one workspace, and nothing else breaks. This
guide walks through a module in the order you build one, and every rule it states names the file that holds it.

Two modules serve as examples:

- `platform` is the worked example: a real module with one table, ten operations, one job, two events, two audit
  entries, a data plan, nine agent tools and a web page. Its code is in `crates/modules/platform`, its contract in
  `crates/contracts/platform-api` and its page in `packages/features/platform`.
- `words` is the smallest whole module: one table, two operations, an event with a consumer, a job, a service and a
  data plan. It lives with the tests of the host in `crates/module-api/tests/example_module`.

Commands written as `just <task>` come from the `justfile`. Commands written as `node tools/...` are plain Node and need
no build.

## 1. Tiers: what may depend on what

Every crate sits in a tier. The folder of a crate says its tier, and `tools/check-crate-tiers.mjs` refuses an edge that
goes upwards, a cycle, and a module or plugin that depends on another module or plugin.

| Tier | Folders | What a module may use from it |
|---|---|---|
| T0 core | `crates/core`, `crates/test-utils` | names, ids, time, the principal, access rules, problems. `test-utils` in tests only |
| T1 contracts | `crates/plugin-api`, `crates/contracts/<name>` | the manifest, tool notes, settings forms, the events of other modules, services of other modules |
| T2 primitives | `crates/{db,http,auth,vault,jobs,events,fetch,metrics}` | tables, routes, the caller, jobs, events, audit |
| T2 libraries | `crates/libs/<name>` | small shared rules without a database |
| T3 host | `crates/module-api`, `crates/plugin-host`, `crates/test-controls` | the `Module` trait and the `ModuleContext` |
| T4 parts | `crates/modules/<id>`, `crates/plugins/<id>` | never another module or a plugin |
| T5 composition | `crates/{api,worker,web,mcp,server,admin}` | names the modules; a module never depends on it |
| T5 client | `crates/pinler` | the program `pinler` speaks the public API: it sees the core, contracts and libraries only |
| T6 proof | `crates/integration-tests` | everything: it starts the whole program and looks at it from outside |

The tier list also stands at the top of the root `Cargo.toml`, with one member per line under the heading of its tier.
A test that needs a running server with every module and plugin of the build goes into `crates/integration-tests`.

Three rules follow from the tier guard (`tools/check-crate-tiers.mjs`):

- **A module never imports another module.** It asks for a service through a contract crate, or it reacts to an event
  (sections 7 and 10).
- **Only the composition root names modules and plugins**: `crates/api/src/compose.rs`, and later the cross-crate
  tests.
- **What helps tests stays out of the product.** `crates/test-utils` and the feature `testing` of a crate (for example
  `ever-pinler-db` with `features = ["testing"]`) are allowed in `[dev-dependencies]` only.

The guard also checks crate names: a module in `crates/modules/<id>` is called `ever-pinler-mod-<id>`, a plugin in
`crates/plugins/<id>` is `ever-pinler-plugin-<id>`, and a contract in `crates/contracts/<name>` is
`ever-pinler-<name>-api` (the `-api` is added once).

## 2. The crate and its wiring

A module is a crate in `crates/modules/<id>`. Its id is lower-case words joined by hyphens (`ModuleId` in
`crates/core/src/name.rs`), for example `platform` or `public-tools`, and it never changes once released: table names,
event types and saved settings start with it.

Copy `crates/modules/platform/Cargo.toml` and change the name and the description. It takes `[lints] workspace = true`
and its dependencies from `[workspace.dependencies]`. The tests of `platform` turn on the feature `testing` of
`ever-pinler-db` and `ever-pinler-jobs` in `[dev-dependencies]`.

Inside the crate, `platform` keeps one file per concern: `src/lib.rs` (the `Module` implementation), `src/http/` (the
routes), `src/views/` (what the routes answer), `src/change.rs` (writes with their event and audit entry),
`src/checks/` (the table, its migration and its job), `src/data.rs` (the data plan) and `src/agents.rs` (the agent
tools).

A new module touches four places outside its own crate. This is the wiring set:

1. `Cargo.toml` at the root: one line in `members` under `# T4 modules and plugins`, and one line in
   `[workspace.dependencies]`, as `ever-pinler-mod-platform = { path = "crates/modules/platform" }`.
2. `crates/api/Cargo.toml`: a feature with the id of the module (`platform = ["dep:ever-pinler-mod-platform"]`), the
   module in the sets `full` and `desktop` where it belongs, and the optional dependency.
3. `crates/api/src/compose.rs`: one line behind the feature,
   `let registry = registry.module(ever_pinler_mod_platform::PlatformModule);`.
4. `tools/test-floors.json`: one line with the number of tests of the crate (section 12).

The lock files change with the wiring set and are committed with it: `Cargo.lock` names the new crate, and every cargo
line of the `justfile` passes `--locked`. A feature package (section 11) adds its lines to `pnpm-lock.yaml`, and the
check of a pull request installs with `--frozen-lockfile`.

A module with a contract crate (section 10) wires that crate too: a line in `members` under `# T1 contracts`, one in
`[workspace.dependencies]` (`ever-pinler-platform-api = { path = "crates/contracts/platform-api" }`), the dependency in
the `Cargo.toml` of the module (`ever-pinler-platform-api.workspace = true`) and a line in `tools/test-floors.json`.

`crates/server/Cargo.toml` passes `full` and `desktop` on to `crates/api`, so the server needs no change. A scaffold
that writes the wiring set and a check that a new module changes nothing else are not built
yet.

## 3. The manifest

`Module` (in `crates/module-api/src/module.rs`) is the only thing the host learns about a module. Every function on it
only declares; it is also called where there is no database, to write the API document or to check a build. Only
`id` and `manifest` have no default.

```rust
const ID: ModuleId = ModuleId::from_static("platform");

impl Module for PlatformModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn manifest(&self) -> Manifest {
        let summary = "Shows what runs here and lets you switch it on and off.";
        let version = Version::new(0, 1, 0);
        Manifest::module(ID, "Modules and plugins", summary, version).always_on()
    }
    // ...
}
```

Names are typed. `ModuleId::from_static`, `TableName::from_static`, `JobKind::from_static` and the others check their
rule at compile time when they stand in a constant (`crates/core/src/name.rs`).

What a module's manifest can say (`Manifest` in `crates/plugin-api/src/manifest.rs`):

| Builder | Means |
|---|---|
| `Manifest::module(id, title, summary, version)` | the title and sentence the Modules page shows |
| `.always_on()` | no workspace can switch it off. `platform` uses it, because its page switches the others on again, and `delivery`, because a link that ends all mail works whatever else is off |
| `.phase(Phase::Preview)` | shown as a preview; `Retiring` is shown as "Will be removed" |
| `.provides::<dyn C>()` | it fills the contract `C` (a service, section 10) |
| `.requires::<dyn C>()` | the server does not start when nobody fills `C` |
| `.uses::<dyn C>()` | it uses `C` when it is there |
| `.extensible_by::<dyn C>()` | plugins may fill `C` for it |
| `.declares::<D>()` | it declares one or more `D` for the feature that reads them (section 7) |
| `.env(EnvVar)` | a variable it reads; `cx.env()` gives the values of the declared ones |
| `.settings(fields)` | what an owner can set for the workspace; `cx.settings::<T>(&scope)` reads it with defaults filled in |

`module_problems(&module, &platform_version)` in `crates/module-api/src/check.rs` lists everything a module declares
that does not fit together. The server starts with none of them, and every module has a test that asks for an empty
list (section 12). It refuses, among others: a manifest of a plugin, an id other than `id()`, the id `host`, an event
whose type starts with another module's id, an event with personal data, two jobs or tasks or events or tools with the
same name, a service in the manifest that is not registered or the other way round, a table of workspace data that no
data plan covers, and a route that needs an undeclared permission.

## 4. Tables, migrations and the data plan

### Tables

A table belongs to the module that makes it, and its entity is private to the crate, so no other module can read it.
Every table name starts with the module's id, with hyphens turned into underscores (`ModuleId::table_prefix` in
`crates/core/src/name.rs`): `platform_settings_checks`, `words_entries`, `public_tools_checks`.

A table is declared in the migration set, with its entity, and made in a migration:

```rust
fn migrations(&self) -> Option<MigrationSet> {
    let checks = TableDecl::workspace(checks::TABLE).entity(checks::Entity);
    Some(MigrationSet::of_module(&ID, checks::migrations, vec![checks]))
}
```

- `TableDecl::workspace(name)` is a table with the data of workspaces. `TableDecl::listed(name, NoPolicy::.., reason)`
  is one without a row policy, with the reason in words: `Persons` (about persons, who belong to no workspace),
  `BeforeWorkspace` (asked before anyone knows the workspace) or `Installation` (serves the whole installation). See
  `crates/db/src/migration.rs`, and `crates/modules/projects/src/tables/mod.rs` for a listed table.
- `.frozen()` is for rows that never change once they are there, such as a saved version or a yes: the role of the server
  may read them and add to them, and Postgres refuses it everything else. Only the role that owns the tables erases and
  moves them, with their workspace. `.unchanging()` is for rows that never change and may go, such as a saved version that
  nobody approved. What has to stay is held by a reference from a frozen table.
- `.entity(Entity)` names the SeaORM entity of the table. Every test with a database then compares the entity with the
  table: columns, types, and which can be empty. `tools/check-entity-drift.mjs` refuses an entity that no declaration
  names.
- `MigrationSet::of_module` keeps its own record of what was applied, in the table `<prefix>migrations`, and refuses a
  table whose name does not start with the prefix (`MigrationSet::problems`).

### Migrations

A migration is a SeaORM `MigrationTrait` with a name that starts with its number (`m0001_settings_checks` in
`crates/modules/platform/src/checks/mod.rs`). A table of workspace data is made with
`create_workspace_table(manager, statement)` from `crates/db/src/tables.rs`: the statement leaves out the workspace, and
the helper adds the column `workspace_id`, its reference to the host table `host_workspaces` and the row policy.

```rust
let checks = Table::create()
    .table(Entity)
    .col(text(Column::Part))
    .col(uuid(Column::Id))
    // ...
    .primary_key(Index::create().col(Column::WorkspaceId).col(Column::Part))
    .to_owned();
create_workspace_table(manager, checks).await
```

The index that starts with `workspace_id` stays with the module, because only the module knows what it sorts by. In
`platform` it is the primary key; in `words` it is a separate index on `(workspace_id, created_at)`
(`crates/module-api/tests/example_module/store.rs`). The test
`the_tables_of_this_build_keep_every_rule_together` in `crates/server/tests/product.rs` checks the tables of the whole
build against a database (`table_problems` in `crates/db/src/tables.rs`): a table nobody declares, the column
`workspace_id`, an index that starts with it, a row policy that binds every command and is not forced, the columns of
each entity, and a reference to a table of another owner.

Rules that hold for every migration:

- **SQL text only where the builders cannot reach.** `tools/check-no-raw-sql.mjs` refuses the database driver as a
  dependency outside the crates that open connections, and SQL as text outside migrations and a short list of files.
- **No lock clause.** `tools/check-lock-clauses.mjs` allows row locks only in the job queue. Compare and set instead, or
  queue a job.
- **A released migration never changes.** `tools/check-migration-lock.mjs` compares every migration with
  `tools/released-migrations.json`. The list is empty until the first release, so every migration may still change
  today.

### The data plan

Every module with a table of workspace data has a data plan: what happens to its rows when a workspace is exported,
erased or moved, and what a demo workspace holds. The trait is `DataPlan` in `crates/module-api/src/data.rs`:

| Function | Does |
|---|---|
| `tables()` | the tables it covers: every table of the module that holds data of workspaces |
| `export(cx, txn, workspace, sink)` | writes every row of the workspace into the sink |
| `erase(cx, txn, workspace)` | erases every row of the workspace |
| `relocate(cx, txn, from, to)` | gives every row of one workspace to another; a sealed value is sealed again for the new one |
| `demo(cx, txn, workspace)` | fills an empty demo workspace; does nothing by default |
| `personal()` | what it holds about single people: `Personal::Held` with a `PersonPlan`, `Personal::Nothing` with the reason, or `Personal::NotAsked` with the sentence that tells a person where to look |

The plans of every module in the build run whether the module is switched off or not, with a transaction of the role
that owns the tables. That role sees every workspace, so every query in a plan filters by the workspace it was given.

A module asks for this work with an order, placed in its own transaction with `cx.workspaces().order(txn, order)`:
`WorkspaceOrder::Erase`, `WorkspaceOrder::Move`, or `WorkspaceOrder::FillDemo` for a workspace of the kind `Demo`. The
host carries it out once the transaction is kept, in `crates/life-cycle/src/orders.rs`, and tries an order that failed
again later, waiting longer each time. A fill empties the demo workspace and runs `demo` of every running module, all in
one transaction, so a fill that fails leaves the demo as it was. While a fill of a workspace waits, a second order for it
is not placed. A server with the demo on answers `/ready` only once each workspace of the demo was filled once
(`crates/server/src/demo.rs`); `identity` places the fills, every `PINLER_DEMO_RESET_HOURS`.

Every data plan says in `personal()` what the module holds about people, or the server does not start. The trait is
`PersonPlan` in `crates/module-api/src/personal.rs`: `erase_outside` erases what lies outside of the database, `erase_person`
erases the rows about one person, both step by step, and `export_person` writes the rows into a sink. They get every id the
person has and had, a project when only that one is meant, and a time in `before` when only older rows go. The transaction is
limited to their workspace. When somebody is erased, the host asks every module of the build, on or off, in
`crates/life-cycle/src/erases.rs`. One that fails, panics or does not end is asked again later and stops no other. A day
later each one is asked once more, for a row that a request wrote meanwhile. A module that cannot find the person by the ids
says `Personal::NotAsked`, and one that finds only a part of it says where to look for the rest in `look_as_well`; the order
and the export name both. Only the module that keeps the people orders an erase, with
`cx.person_data()`; `tools/check-proof-makers.mjs` refuses it everywhere else. A table that never changes (`frozen()`) may
not name a person: an approval for one person holds a `PersonMark` (`crates/core/src/id.rs`), and so does every other row of
that kind.

The plan of
`platform` is `crates/modules/platform/src/data.rs`, and its queries are `all_of`, `erase` and `relocate` in
`crates/modules/platform/src/checks/mod.rs`. When both workspaces of a move hold a check for the same plugin, the
target keeps its own.

## 5. The tenant scope

Every read and write of workspace data runs in a transaction that names the workspace:

```rust
let txn = cx.txn(&caller.scope()).await?;
let entries = store::list(&txn).await?;
```

- `cx.txn(&scope)` gives a `TenantTxn` (`crates/module-api/src/context.rs`). The transaction sets the workspace for the
  row policy, so a read needs a transaction too.
- **Every store function takes `&TenantTxn` and filters by `txn.scope().workspace()` itself.** The row policy is a
  second guard. It binds the role the server runs as when the environment names one (`PINLER_RUNTIME_DATABASE_URL`),
  and never the role that owns the tables. Where it stands alone it is also slow: Postgres asks it again for every row
  a statement looks at, and once for the whole statement when the statement names the workspace.
- Data plans get a plain `&Txn` of the owner role and filter by the workspace they were given.
- An id that comes from a caller is looked up in the caller's workspace before it is used. The database checks a
  reference without the row policy, so a row of one workspace could otherwise point at a record of another.
- The scope of a request is `caller.scope()` (`SignedIn` in `crates/auth/src/lib.rs`), the scope of a job is
  `job.scope()?`, the scope of an event is `envelope.scope()`, which is `None` for an event that belongs to no
  workspace.
- A call to another server for a workspace goes through `cx.outbound_for(&scope)`, which keeps it within the share of
  that workspace (`crates/module-api/src/outbound.rs`). `cx.outbound()` is for the installation itself.

The isolation probe (`Probe` in `crates/db/src/testing/probe.rs`) proves the filters for every table; section 12 shows
the test.

## 6. Operations and their policy

An operation is an axum handler with a `#[utoipa::path]` declaration. That one declaration builds the route, the API
document, the TypeScript client and the agent tool.

```rust
#[utoipa::path(
    patch,
    path = "/v1/platform/modules/{id}",
    operation_id = "switchModule",
    params(("id" = String, Path, description = "The id of the module.")),
    request_body = SwitchPart,
    responses((status = 200, body = ModuleView))
)]
pub(super) async fn switch_module(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
    Body(asked): Body<SwitchPart>,
) -> ApiResult<Json<ModuleView>> {
```

- Extractors come from `ever_pinler_http`: `Body<T>` checks the body against the schema of `T` before the handler runs
  (`crates/http/src/body.rs`), and `Path`, `Query` and `Paging` read the address. A body type derives `Deserialize` and
  `ToSchema` and refuses unknown members with `#[serde(deny_unknown_fields)]`.
- The caller is `SignedIn` (or `Option<SignedIn>` where a credential is optional) from `ever_pinler_auth`.
- A handler answers `ApiResult<T>`. A refusal is a `Problem` (`crates/core/src/problem.rs`): a status, a stable `code`
  and the `message` a person reads, for example `Problem::bad_request("Enter a word.")`.

### The router and the policy

`Module::router()` returns a `ModuleRouter` with one handler per call. The policy goes with the route, so a route
without a policy does not compile (`crates/modules/platform/src/http/mod.rs`):

```rust
ModuleRouter::new()
    .route(
        routes!(modules::switch_module),
        OperationPolicy::new(owners(DEMO_STAYS), agents::switch_module()),
    )
```

`OperationPolicy::new(access, tool)` takes the access rule and the agent tool (section 9). It can add
`.request_key(RequestKey::StoredAnswer { required })` for idempotent writes, `.rate(RateClass::Costly)`,
`.max_body_bytes(n)`, `.max_seconds(n)` and `.origins(Origins::Any)` (`crates/http/src/policy.rs`). The policy is
exported in the API document as `x-pinler-policy`, and the host builds its checks from it.

The server checks it again when it is put together: an operation in the document of a module without a policy
stops it with "<module>: <method> <path> says nothing about who may call it" (`without_policy` in
`crates/api/src/document.rs`). No module may declare an operation whose path fits `/v1/local/launch`, where the
desktop app is launched, with any method and on any installation; a pattern such as `/v1/local/{name}` fits it too.
The start stops with "The operation <id> claims /v1/local/launch, where the app of a
desktop is launched. Give it another path." (`launch_is_free` in `crates/server/src/running.rs`).

Operation ids, tool names, paths and the names of `ToSchema` types are shared by the whole build, the host included.
Two parts that claim one stop the start with "<module>: <what> is taken by <written> of <owner>", or "<module>: the
schema <name> of <owner> is another one" for two different types with one name (`crates/api/src/clashes.rs`). So a
module names its body and answer types after itself.

### Who may call an operation

The access rule is data, in `crates/core/src/access.rs`. Routes that share a rule start from one value and change what
differs:

| Builder | Who |
|---|---|
| `AccessRule::signed_in()` | every member of the workspace; a viewer reads and changes nothing |
| `AccessRule::owners()` | owners; an operator key counts as one, an integration key never does. A change is refused to every assistant, also to one that works for an owner: `needs_person`, before the handler runs |
| `AccessRule::operators()` | whoever runs the installation |
| `AccessRule::anyone()` | with or without a credential |
| `AccessRule::link(kind)` | anyone with a public link of that kind, which opens one record |
| `.integration(scope)` | also an integration key that holds the scope |
| `.account_to("set up modules and plugins")` | not a visitor without an account, who reads "Sign up to set up modules and plugins." |
| `.not_in_demo(sentence)` | the public demo refuses it with this sentence |
| `.needs(permission)` | only a role that holds a permission the module declares in `permissions()` |
| `.viewers_too()` | a viewer may make this change, because it concerns the person |
| `.browser_too()` | also the session of a browser, because a page of the web app calls it |
| `.not_from_browser()` | not the session of a browser, where the rule it started from allowed one |
| `.approves("/projects/{id}/content")` | it records a yes: only a person, which is whoever has a session, or whoever opened a page of the app with the key of the operator. A program reads where a person does it, `needs_person` with the address in `approveAt`, before the handler runs. Its agent tool says that a person decides (`a_person_decides`), or the server does not start |
| `.approving_keys_too()` | after it: also an integration key an owner gave the right to approve. Not for a text the public reads |
| `.a_person_decides_at("/projects/{id}/submissions")` | it takes a decision that is a person's and records no yes of its own, such as that a letter went out. An assistant reads where a person does it, `needs_person` with the address in `approveAt`, before the handler runs. For everybody else, keys included, the rest of the rule stays as it is. A tool whose note says that a person decides needs this or `.approves(..)`, or the server does not start |

**An assistant is a caller of its own kind** (`Caller::Assistant` in `crates/core/src/principal.rs`): a run in which a
model works while nobody sits there. No credential of a request stands for one, only the process itself makes it. A rule
is decided for it with the role of whom it works for at that moment, so it never does more than they may, and what only
the operator does is refused to it also when it works for the local owner. It is never somebody in person: `InPerson`
says no, `Approver::of` answers `needs_person`, and `person()` names nobody. What a person decides is refused to it by
the rule of the operation, with the page where they do. An operation that treats a key as a program treats an assistant
the same way. `crates/api/tests/assistants.txt` holds what every rule of the build says to one; a
rule nobody had before stops the test until its line is read and stored. What is a person's is judged by what comes of it
and not by the word "approve": something that goes out in their name, that is gone for good, that lets somebody in or
that spends every month gets `.a_person_decides_at(page)`. `crates/api/tests/assistants.rs` asks about every change with
such a word in its name and about every change without a tool.

**A run of an assistant calls with a pass** (`RunPass` in `crates/http/src/pass.rs`), a value of the process that no
header, cookie or body can be. It names the person, the workspace, the project and the tools of one step, and the guard
asks it before the rule of the operation. A run gets a tool when three things hold: the tool stands in
`crates/http/src/unattended.txt`, its step names it, and the address is in its own project. Anything else is
`outside_its_list`, also when its person is an owner; the record of another project is `not_found`. Then the rule is
decided with the role the person has at that call, so whoever leaves a workspace or becomes a viewer takes that from
their runs with the next call. Only `crates/modules/agents` may make a pass, and `check-proof-makers` says so. A module
calls with one through `AgentTools::offered_to_run` and `AgentTools::call_in_run`. `crates/api/tests/unattended.rs`
sends a run of an owner to every operation of the build.

**An operation is closed to a browser by default.** The field `browser` of the rule says whether the web app may call
it with the session of a browser, and every constructor above leaves it off: `signed_in()`, `owners()`, `operators()`,
`anyone()` and `link(kind)` let programs in, with a key, and nothing else. An operation that a page of the web app calls
ends its rule with `.browser_too()`. A browser session that calls an operation without it gets `404` with "Unknown
operation.", the answer of an operation that does not exist. A change sent from a page of another site gets `403`
with the code `wrong_origin` (`FromBrowser::admit` in `crates/http/src/browser.rs`).

**A page opened by a shared link.** Such a page reads the token of its link from the part of its address after `#`
and sends it as `Authorization: Bearer`. The web app takes that header away from every call, except a token of the
shape of a link a page opens (`LINK_SHAPES` in `crates/http/src/browser.rs`, where a new kind of link adds its line).
Only a route of that kind, `link(kind)`, gets it back, whatever its rule says about browsers, and there every cookie
of the browser is taken away, so no session or chosen workspace counts. Another credential, or none, reads the one
404 of the module. The tests in `crates/web/tests/front/links.rs` hold it.

**The query.** An operation that declares no query names keeps its whole query, from a program and through the web app
alike. One that declares some refuses an unknown name from a program (`Operation::check_query` in
`crates/http/src/operations.rs`), and through the web app keeps only the names it declares, the first value of each
(`FromBrowser::tidy` in `crates/http/src/browser.rs`). So the address an account elsewhere sends a person back to
declares no query names, because that service chooses them (`code`, `state`), and like every operation a page reaches
its rule ends with `.browser_too()`. The test `a_person_sent_back_by_an_outside_account_brings_its_whole_query` in
`crates/web/tests/front/calls.rs` holds it.

The rules of `platform` (`crates/modules/platform/src/http/mod.rs`): reading is for every member and for an integration
key with the scope `read`, changing is for owners, and the public demo keeps its modules as they are. Only what the page
of the module calls is open to a browser:

```rust
let reads = || AccessRule::signed_in().integration(READ);
let people_read = || reads().account_to(FOR_ACCOUNTS).browser_too();
let owners = |demo: &str| {
    AccessRule::owners()
        .account_to(FOR_ACCOUNTS)
        .not_in_demo(demo)
        .browser_too()
};
```

The lists of modules and plugins use `people_read()`, and every change uses `owners(...)`, so the page reaches them.
`GET /v1/platform/me` and the list of tools use `reads()` and the list of seams `AccessRule::operators()`: those are
for programs and agents only.

**Every module lists in a test which of its operations are open to a browser.** One test sends each of them as a page
of the app and expects an answer; another sends the others and expects "Unknown operation.". In `platform` they are
`a_page_of_the_app_reaches_what_the_page_of_the_module_calls` and
`a_page_of_the_app_does_not_reach_what_only_programs_call` in `crates/modules/platform/tests/platform/access.rs`. They
send through `page_sends` of `crates/modules/platform/tests/platform/support.rs`, which adds a cookie and the origin of
the app and marks the request with `FromBrowser::mark`. The helper is private to those tests, so a new module writes
the same one in its own tests; today only `platform` has these two tests.

### A module that is switched off

The guard asks the host whether the module of an operation is on for the caller's workspace before the handler runs
(`crates/auth/src/guard.rs`). When it is off, the answer is a `403` problem with the code `module_off` and the sentence
"This module is switched off here. An owner can switch it on in Settings." (`module_off` in
`crates/http/src/switches.rs`). A handler never checks this itself.

A job of the module waits until it is on again, and is cancelled after seven days. A job that queues the next one of its
kind, such as one read a day, stops for good then. A module with such jobs implements `Resume`, which queues them from
the rows they are about, and names it in `consumers()` as `resumed(ID, ...)` (`crates/module-api/src/resume.rs`;
`crates/modules/visibility/src/resume.rs` is an example). `crates/api/tests/whole_server/chains.rs` holds the list of
every kind of job: it goes on by itself or it ends.

### The API document

After a change of an operation, `just openapi` writes `contracts/openapi/pinler-api.v1.json`, moves the new tool names
into `contracts/tools/names.json` and generates the TypeScript client. A test of `crates/api` fails when the committed
document differs from the build.

A ported module compares its operations with the old API: `node tools/openapi-diff.mjs --owner 025` lists what the
operations of spec 025 still miss against `contracts/openapi/old.json`. Once a row of `port/operations.csv` is closed,
`node tools/openapi-diff.mjs` fails on any difference that has no row with its reason in
`contracts/openapi/changes.csv`.

## 7. Events and audit

### Events

The events of `platform` are types in its contract crate, so other modules can read them without depending on the
module (`crates/contracts/platform-api/src/lib.rs`):

```rust
impl Event for ModuleSwitched {
    const TYPE: EventType = EventType::from_static("platform.module.switched.v1");
    const DESCRIPTION: &'static str = "An owner switched a module on or off for the workspace.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        None
    }
}
```

- The type is `<module>.<thing>.<verb>.v<number>` (`EventType` in `crates/core/src/name.rs`), and its first word is the
  id of the module that sends it.
- The audiences (`crates/contracts/events/src/lib.rs`) are `Parts` (other modules and plugins), `WebApp` (the web app
  of the same workspace) and `Webhooks` (addresses a workspace registered).
- **No personal data.** A payload holds ids, states, times and numbers. A text field is refused unless it says with
  `x-public` why everybody may read it (`crates/contracts/events/src/personal.rs`). `module_problems` runs this check
  for every declared event.

The module declares what it sends in `events()` with `EventDecl::of::<ModuleSwitched>()`, and sends it in the
transaction of the change: `cx.events().emit(&txn, &switched).await?` (`crates/modules/platform/src/change.rs`). If the
transaction is undone, the event is gone too. An event the module did not declare is refused when it is sent.

A change that no person made has a cause (`Cause` in `crates/core/src/record.rs`): the record behind it and how many of
them stand in a row. A consumer that changes something begins its transaction with
`.caused_by(envelope.cause.clone())`, and every event it sends then carries the cause on. That way an automation sees
that it set itself off. A receiver outside of the installation gets the event without it.

**An event with the audience `Webhooks` may leave**, so the crate of its type says once how it reads outside, with an
`OutsideEventDecl` (`crates/contracts/receivers-api/src/outside.rs`): a sentence for the list a person ticks, the kind of
its record, a made-up event as the example, and where the newest state of the record can be read.

```rust
OutsideEventDecl::of(&example, RecordKind::from_static("contact"), "Somebody left an audience.")
    .called(OutsideName::from_static("subscriber.unsubscribed.v1"))
    .read_at("/v1/subscribers/{record}")
```

The module registers each in `services()` with `registrar.says(…)` and names `OutsideEventDecl` in its manifest
(`outside_events()` in `crates/contracts/subscribers-api/src/event.rs`). The page of a receiver, the list of events of
the API and its documentation are made of these declarations. The server does not start when an event leaves and nobody
says how, when a declared event does not leave, when it does not say which project it is of (`projectId`, or
`.of_workspace()` when it can be of the whole workspace), when it has a field that never leaves (`NEVER_OUTSIDE`), or
when two events have one name outside. A published name keeps its meaning: fields are only added, and something
different gets the next number. The test of the module compares its declarations with
`crates/contracts/receivers-api/data/events-out.yaml` through `differences_from_table`.

A module that reacts to an event declares a consumer in `consumers()`:
`ConsumerDecl::of::<WordAdded>(TaskName::from_static("measure-new-words"), MeasureNewWords)`, with a handler that
implements `EventConsumer` (`crates/module-api/tests/example_module/words.rs`). A delivery to a consumer is a job of the
host (`crates/jobs/src/lib.rs` says delivery is at least once), so a consumer does no harm when it runs twice: the
example queues its job with the id of the event as the key.

A module that wants every event for an audience, also of modules that come later, declares a listener in `listeners()`:
`ListenerDecl::new(name, Audience::Webhooks, question, handler)` (`crates/events/src/listener.rs`). The question is asked
in the transaction that sends the event: "does anybody in this workspace want this?" It reads one row over an index and
never writes, and when nobody wants the event, no job is made. The events that may leave can be read again for a month,
by this module alone: by their ids with `cx.events().leaving(…)`, and as a list with `cx.events().leaving_after(…)`. The
list never skips one: an event gets its number when somebody asks for the list, so only events of changes that are kept
have one, and one that asks at a time gives them (`crates/events/src/leaving.rs`).

### What a module declares

Pages and features that work with every module name none of them. A module says once what it has, and whoever needs it
asks all modules at once. What the shell reads is declared with a function of `Module` in `crates/module-api`:

| Function | Declares | For |
|---|---|---|
| `alerts()` | an event that is news for a person | alerts |
| `turns()` | a kind of record that waits for a decision | Your turn, on Home |
| `running()` | work that goes on by itself, which a person can pause | Running now, on Home |
| `cards()` | its records as one line each | the search, the chat, every page that shows a record of another module |
| `uses()` | what it makes out of a record of another module | the button "Use this" |
| `holds()` | which of its records use a record of another module | "Where is this in use", the warning before something is deleted |

What one feature reads stands in the contract crate of that feature, and is declared in `services()`:

| Declaration | Crate | Says |
|---|---|---|
| `PersonField` | `crates/contracts/people-api` | a fact about a person that rules, lists and texts can use |
| `TimelineDecl` | `crates/contracts/people-api` | an event that is a line in the history of a person |
| `MessageOwner` | `crates/contracts/delivery-api` | whether a mail that waited is still wanted, asked right before it goes out |
| `ElsewhereDecl` | `crates/contracts/inbox-api` | records people talk under in public, such as a mention, as rows in the inbox |
| `TriggerDecl` | `crates/contracts/automation-api` | something that can start an automation |
| `ActionDecl` | `crates/contracts/automation-api` | something an automation can do |
| `OutsideEventDecl` | `crates/contracts/receivers-api` | how an event that may leave Pinler reads outside |

A whole module with a start and with steps, and what the engine asks of each, stands in
`crates/plugin-host/tests/host/automation.rs`.

A module whose events should reach people as alerts declares each kind in `alerts()`:
`AlertDecl::on::<ClicksFell>(AlertKind::from_static("clicks-fell"), "Clicks fell", read)`, where `read` finds the
`Occasion` in the event (the project, the run it names, when it was observed) or answers nothing when this event is no
occasion for this kind; several kinds may share one event, as the kinds a finished run names in its `trigger` do
(`crates/modules/submissions/src/alert_kinds.rs`, `crates/modules/site-data/src/alert_kinds.rs`). The module of alerts
learns the kinds of the build from `Registry::alert_kinds()` and names no other module. Two modules that declare one
kind keep the server from starting.

A record that waits for a decision of a person gets a row in "Your turn". The module declares each kind in `turns()`:
`TurnDecl::new(form, reader)`, where the form holds the sentence, the button, the permission of who may decide and the
place in the list, and the reader finds the records that wait now, for the first fill
(`crates/module-api/tests/example_module/words.rs`). It opens and closes the row with `turns.list@1`
(`crates/contracts/turns-api`) in the transaction that changes the record, and goes on without a row when that module is
off. A record that says itself until when it waits or who has it hears of "later" and "give" with
`TurnDecl::followed_by`. Two modules that declare one kind keep the server from starting.

What a module declares for others runs in its own context. The module of the list asks with `cx.waiting()` and gets the
rows, never that context: a module reaches another one through its services and its declarations and in no other way.

Four more declarations let others show what a module has, without knowing it: `running()` for work that goes on by
itself, which a person can pause (`crates/module-api/src/running.rs`); `cards()` for its records as one line each, in
the search and the chat (`crates/module-api/src/cards.rs`); and `uses()` for what it makes out of a record of another
module, "Use this" (`crates/module-api/src/uses.rs`). `holds()` finds which of its records use a record of another
module, for "Where is this in use" and the warning before something is deleted (`crates/module-api/src/holds.rs`); its
answer is for reading and is no lock, names 20 records for each one it was asked about, and marks where there are more and
where one uses it that the caller may not see. Whoever shows them asks with `cx.running()`, `cx.cards()`, `cx.uses(&scope)` and
`cx.holds()`, in a request for all modules at once. Each has two seconds, and one that is off or fails is one entry
with the reason beside the answers of the others.

Those are the declarations the shell reads. A feature that works with every module, such as automations, names its own
in its contract crate, as the second table shows: a type that implements `Declaration`
(`crates/core/src/declaration.rs`) holds what is said once and for all, and names the types of what is asked and
answered. A module with something to say depends on that crate alone, names the kind in its manifest with
`.declares::<D>()`, and declares in `services()`:

- `registrar.declares(what, answers)`, where `answers` implements `Answers<D>` and works in the context of its own module;
- `registrar.says(what)`, where the value says everything.

The feature asks with `cx.declared::<D>(&scope)`: `all()` reads what is said, `ask` and `ask_each` ask all modules side by
side, `ask_one` asks one by its name, and `ask_one_within` does that in the transaction of the caller
(`crates/plugin-host/tests/host/asked.rs`). When nobody has the feature, nobody asks.

### Audit

A change that somebody may have to answer for writes an audit entry in the same transaction. The module declares its
entry types in `audit_entries()` and writes them with `cx.audit().write(&txn, entry)`:

```rust
let entry = AuditEntry::by_caller(MODULE_SWITCHED, caller, Door::Api)
    .detail("module", id.as_str())
    .detail("on", on);
cx.audit().write(&txn, entry).await?;
```

The `Door` (`crates/events/src/audit.rs`) says how the change came in: `Api` (the API and the web app), `Tool` (an
agent tool) or `Platform` (work of the platform itself). An entry never holds what a person saved: `platform` writes the
names of the settings that changed and none of their values.

## 8. Jobs and interval tasks

### Jobs

A job is work in the background about one record. The module declares the kind in `jobs()` and queues a job in the
transaction of the change (`crates/modules/platform/src/checks/job.rs` and `src/change.rs`):

```rust
JobDecl::new(CHECK_SETTINGS, CheckSettings)
    .retry(RetrySchedule(Cow::Borrowed(&PAUSES)))
    .limit(LONGEST)

cx.jobs().add(txn, NewJob::about(CHECK_SETTINGS, check).key(check.to_string())).await?;
```

What a kind can say (`JobDecl` in `crates/jobs/src/lib.rs`):

| Builder | Means |
|---|---|
| `JobDecl::new(kind, handler)` | the usual schedule: tried again after 1 min, 5 min, 30 min, 2 h and 12 h, six attempts; ten minutes per attempt |
| `.retry(schedule)` | another schedule; `RetrySchedule::NEVER` for none |
| `.limit(duration)` | the longest one attempt may run. The worker renews its hold until then |
| `.spends_money()` | a second attempt starts only when the handler asked for it. One that ran past its limit, lost its server or could not save its result ends the job |
| `.parallel(n)` | at most `n` at the same time on one server |
| `.prompt()` | for work that somebody waits for: it begins at once, also when long jobs hold every place, because a server keeps one place more for such kinds. At most two minutes per attempt; a longer limit stops the start |
| `.skipped_while_off()` | left out while the module is off; by default a job waits and is cancelled after seven days |
| `.also_on_a_demo()` | runs on the public demo too. A demo never asks another service, so every other kind stays queued there. Only for work on the rows of Pinler itself; `crates/api/tests/whole_server/demo.rs` lists such kinds |

The handler implements `JobHandler` with `run(cx, job)`, and may implement `ended(cx, job, end)` to write on its own
record that the job ended without being done. `job.scope()?` and `job.record()?` say which workspace and which record.
A handler answers with a `JobError`: `JobError::retry(log)` for another try, `Permanent` for none,
`JobError::not_now(why, wait)` and `Waiting(Model | Internet)` to try again later without using up an attempt. A
`DbErr` turns into `JobError::Database` with `?`.

A job of `platform` asks another service and keeps no connection open while it waits: it reads in one transaction,
undoes it, calls, and writes the result in a second one.

### Interval tasks

Work on a clock is an `IntervalTask::new(name, every, handler)` in `tasks()`, with a handler that implements
`TaskHandler` (`crates/jobs/src/lib.rs`). One server runs each turn however many are up, and a server that slept runs it
once and not once for every turn it missed. A task must do no harm when it runs twice. One that finds work in many
workspaces queues a job for each, so one workspace that fails holds up no other:
`crates/modules/submissions/src/weekly.rs` is the example.

## 9. Agent tools

Every operation becomes an agent tool or says why it does not. The tool note is the second argument of the policy
(`crates/modules/platform/src/agents.rs`):

```rust
pub(crate) fn switch_module() -> ToolNote {
    note("switch_module", "Switch a module on or off for the workspace. While it is off, its pages, its operations and its background work are refused, and its data stays.")
        .rename(Member::path("id"), "moduleId")
        .hints(changes())
}
```

- A tool name is lower-case words joined by underscores (`ToolName` in `crates/core/src/name.rs`). A published name
  never changes, because other people's programs call it.
- `ToolHints::reads()` or `ToolHints::writes()`, with `.destructive(..)` and `.idempotent(..)`, tell an agent what the
  tool does (`crates/plugin-api/src/tool.rs`).
- `.a_person_decides(..)` makes the chat wait for the person's yes before a call that stands for their word, such as an
  approval ([Agent tools](agent-tools.md)). `.changes(..)` names the record a change is about, and `.no_outside_text()` says
  that no answer holds words of somebody outside: the chat needs both once it read a text from outside.
- **A tool that changes something says three things**, and `crates/api/tests/notes.rs` names every tool that does not, with
  what is missing ([Agent tools](agent-tools.md), "After a text from outside" and "Taking it back"):
  - `.changes(..)`: the record behind every id it takes, with the tool that reads that record.
  - `.undone_by(..)`: the tool that takes its work back. When that one removes, archives or ends something, each id comes
    from the answer, with `.answer(..)`: the server does not start otherwise.
  - Or a line in that test with the reason: in `STAYS` when nothing takes the work back, in `NAMED_ON_THEIR_PAGE` when no
    tool finds the record by that id. The chat has a list of the second kind too (`ON_THEIR_PAGE` in
    `crates/modules/chat/src/tests/planted.rs`).
- `.rename(member, input)`, `.hide(member)`, `.constant(..)` and `.default(..)` shape the input of the tool from the
  parameters and body of the operation.
- An operation that is no tool says why: `ToolPolicy::exempt("An agent gets the list of tools from its own protocol.")`.
- **A tool never takes a secret.** The operation that saves an account of `platform` has the tool `connect_plugin`, whose
  note says `.handler(HandlerTurn::Instead)`: a `ToolHandlerDecl` in `tool_handlers()` answers with the link to the page
  where a person enters the secret.

`contracts/tools/names.json` is the contract of the names: `present` holds the tools of this build, `to_come` the names
of the old server that are not built yet. `just openapi` moves a name from `to_come` to `present` when its operation is
built, and `node tools/check-tool-names.mjs` refuses a name that disappears unseen. A ported module keeps the old name
and the old input of each tool.

The tool server (`crates/mcp`, role `mcp`, port 4312) serves these tools to agents over the protocol of agent tools at
`/mcp`. It needs nothing from a module beyond the note: it asks the credential provider of the API who calls, lists
the tools the guard would let that caller call in the modules its workspace switched on, and sends each call to the
API router of the same process with the caller's credential, so the guard, the rate limits and the records are those
of the operation. Each call carries the request number of the agent's request, so its log line and the operation's
share it. Every request to `/mcp` counts once against the standard limit of the caller, and one body holds at most 100
messages. No input of a tool may stand for a header the tool server writes itself: `Authorization`, `Cookie`, `Host`,
`X-Pinler-Workspace` and `Content-Type` are refused when the tools are read. `tests/golden/tools` holds what the old
server answered; `crates/mcp/tests/tools` replays it.

## 10. Services of other modules

A module that needs something from another module asks for a **service**: a trait in the other module's contract
crate, written with the macro `contract!` from `ever_pinler_core` (`crates/module-api/tests/example_module/words.rs`):

```rust
contract! {
    /// What other modules may ask about words.
    pub trait Words = "words.counts" @ 1, Service {
        /// Counts the words of the workspace of the call.
        fn count(Nothing) -> WordCount as "count", resend Safe;
    }
}
```

The module that offers it names it in its manifest with `.provides::<dyn Words>()` and registers it in `services()`
with `registrar.provide::<dyn Words>(|cx| Arc::new(WordsService(cx.clone())))`. A module that asks for it calls
`cx.service::<dyn Words>(&scope).await`. The answer is `Unavailable` when the module is not in the build or is off for
the workspace, and the caller goes on without it.

A plugin that works with the account a workspace saved is asked for with `cx.connected::<C>(&scope, &part)`. To try
account fields before they are kept, for example a key a person pastes, `cx.connected_with::<C>(&scope, &part,
fields)` builds the plugin with the saved account and these fields over it, and writes nothing. A failure of that
call names the fields, never their values. Once the plugin answered, the module saves the fields with
`cx.parts().save_account`, so a refused key never replaces one that works.

A workspace can keep more accounts of one plugin beside the first, each under an id and a label, for example one
Search Console account per client: `cx.parts().save_more_account(&txn, &part, id, label, fields)` saves one and
`remove_more_account` removes it, and `PartState::more_accounts` lists them by label, never with their values.
`cx.connected_as::<C>(&scope, &part, Some(id))` builds the plugin with that account in place of the first, and `None`
asks for the first, as `connected` does. A module that reads with one of them keeps its id beside what it reads, so
each later call reaches the same account.

### How a module sends a mail

Only the module `delivery` sends mail to people. Another module names `.uses::<dyn DeliverySend>()` in its manifest, asks
`cx.service::<dyn DeliverySend>(&scope)` and queues, in the transaction of its own change
(`crates/contracts/delivery-api/tests/documented.rs`):

```rust
/// Somebody who signed up and has to confirm it.
struct SignUp {
    /// This one request. Whoever signs up again makes another one, also when they are the same member as before.
    request: Uuid,
    project: ProjectId,
    sender: SenderId,
    contact: ContactId,
    record: RecordRef,
    at: OffsetDateTime,
}

/// Queues the mail that asks them to confirm. It leaves when the transaction of the sign-up is kept, and never without it.
async fn ask_to_confirm(
    delivery: &dyn DeliverySend,
    call: &Call,
    transaction: &dyn Transaction,
    sign_up: &SignUp,
    text: FinishedMessage,
) -> Answer<Result<(), Problem>> {
    let purpose = Purpose::Service {
        reason: ServiceReason::ConfirmSignUp,
        asked_at: Some(sign_up.at),
    };
    let message = NewMessage {
        key: format!("subscribers:confirm:{}", sign_up.request),
        project: sign_up.project,
        sender: sign_up.sender,
        to: To::Contact(sign_up.contact),
        purpose,
        message: text,
        record: sign_up.record.clone(),
        group: None,
        not_before: None,
        not_after: Some(sign_up.at + Duration::DAY),
        conversation: None,
        reminds_of: None,
        answers: None,
        older: Vec::new(),
        owner: None,
        after_lost_answer: AfterLostAnswer::SendAgain,
    };
    let messages = vec![message];
    let queued = delivery
        .queue(call, transaction, QueueMessages { messages })
        .await?;
    Ok(queued.map(|_| ()))
}
```

- **The key is the message.** The same key again makes no second mail, so a job that runs twice does no harm. It names
  what the mail is and the request behind it, and never a time or a count.
- **A new request is a new key.** Somebody lets the day pass and signs up again: the record is the same as before, so a key
  with the record would send nothing, and they would wait for a mail that never comes. The record alone is enough where it
  can have one such mail only, as a welcome.
- **The person is an id.** `delivery` reads the address right before the send, so the module never holds it.
- **The text is a `FinishedMessage`**, which only the library `crates/libs/message-render` makes, out of a version
  somebody approved.
- **The answer is where the message is now**, and not that it left. What became of it comes as an event, such as
  `delivery.message.sent.v1`, or with `read`. "Do not write" blocks a message at once, and that reason is for the team: a
  public page never repeats it.
- **A yes of a person** is needed for everything but `Service`. The page asks for it, the module passes the `Approval` on
  as it is, and `delivery` compares it with the text, the person and the sender.
- **`owner`** names a `MessageOwner` of the module, for a mail that can wait for days. An owner that is off or does not
  answer counts as no: the mail waits.
- Without the module `delivery` the answer is `Unavailable`, and the page says that nothing can be sent.

A message names its purpose, and the purpose holds what shows that it
may be sent: a consent, the source of an address or a message of the person, and the yes of a person to exactly this text.
Every message is asked about in this order, right before it goes out. The first "no" ends it:

| # | Step | A "no" makes the message |
|---|---|---|
| 1 | `do-not-write` | `blocked` |
| 2 | `proof` | `blocked` |
| 3 | `country` | `blocked` |
| 4 | `sender` | `held` |
| 5 | `pace` | `held` |
| 6 | `send` | `unknown` |
| 7 | `record` | nothing |

A reason that speaks against a message depends on what it is for:

| Reason | service | marketing | outreach | reply |
|---|---|---|---|---|
| `unsubscribe-all` |  | no | no |  |
| `complaint` |  | no | no | no |
| `hard-bounce` | no | no | no |  |
| `erased` | no | no | no | no |
| `legal` | no | no | no | no |
| `manual` |  | no | no |  |
| `not-this-product` |  | no | no |  |
| `not-this-audience` |  | no | no |  |
| `no-proof` |  | no | no | no |
| `source-forbids` |  | no | no |  |
| `country` |  |  | no |  |
| `example` | no | no | no | no |
| `no-address` | no | no | no | no |
| `shared-address` |  | no |  |  |

Somebody who was erased still gets two service mails, when they asked for them themselves: the one that asks them to confirm,
within the hour after they signed up again, and the answer to a request the law gives them, within 30 days. Nothing the project
sends again reaches them. An answer ends with "never again" through its proof. Both tables are written from
`crates/contracts/delivery-api/src/order.rs`, and a test compares them.

### A person and a project

Everybody a project knows is kept by the module `people` (`crates/contracts/people-api`). In code a person is a
`ContactId`, because `PersonId` already names somebody who signs in.

- **One person, one id, several projects.** The same address, or the same login at the same host, is the same
  `ContactId` in every project of a workspace. What a project knows about that person stays with the project:
  `people.contacts@1` answers for one project, and never says that another one knows somebody. Only
  `people.contacts.across@1` looks over all of them, for an owner in person.
- **A module keeps the id beside the project**, in rows of its own, and neither a name nor an address. For a page it reads
  both with `people.contacts@1`, by up to 100 ids at once.
- **A person can have more ids.** After a merge, or a change of address, `Contact::also` names the others. Rows stay on
  the id they were made with. Whoever looks for rows of a person looks for all of their ids.
- **To know somebody is no permission to write.** A person becomes a subscriber by their own yes, and only the module
  `subscribers` hands out a `ConsentProof`. For one letter to somebody who joined nothing, `people` hands out an
  `OutreachProof`, and `inbox` a `ReplyProof` for an answer.
- **Who is erased is gone everywhere.** A module that works with a contract of `people` says in `personal()` what it holds
  (section 4). In a job or an event it names a person by the id alone, so nothing is left behind there.

## 11. The web feature package

A module's pages live in a feature package, `packages/features/<id>`. `packages/features/platform` is the example.

- `package.json` names the package `@ever-pinler/feature-<id>` and depends on the contract, the kit and the runtime
  packages (copy the one of `platform`).
- `src/index.ts` declares the feature with `defineFeature` from `@ever-pinler/contract-feature`:

```ts
export const platformFeature = defineFeature({
  id: 'platform',
  needs: ['platform'],
  labels: { en: { settings: 'Settings', modules: 'Modules and plugins' } },
  texts: [platformTexts],
  accountLinks: [{ id: 'settings', label: 'settings', icon: 'settings', to: '/settings', when: forMembers }],
  settingsSections: [
    { id: 'modules', label: 'modules', position: 10, when: forMembers, view: () => import('./page.tsx') },
  ],
  fragments: ['plugin-'],
});
```

- `needs` lists the server modules the feature works with. When one is off for the workspace, the whole feature is gone.
- `labels` holds the titles of pages and the labels of links and buttons, which load before anything else of the
  feature. Every other text stands in a catalogue: `src/texts/en.ts`, loaded through
  `defineTexts('platform', { en: () => import('./en.ts') })` in `src/texts/texts.ts`. A ported page keeps the exact
  sentences of the old one.
- The places a feature can fill are the fields of `Feature` in `packages/contract/feature/src/feature.ts`: `routes`,
  `navigation`, `accountLinks`, `banners`, `sidePanel`, `headingActions`, `settingsSections`, `homeBlocks`,
  `overviewCards`, `portfolioBlocks`, `ownQuestions`, `providerSections`, `signInScreen`, `emptyWorkspace`, `fragments` and `sharedKeys`.
- An entry of `navigation` names an `area`, a `tab` and the `section` of its page. The frame draws the tabs of an area
  as a row above its pages, and the area as one entry of the menu:
  `{ area: 'health', tab: 'issues', section: 'audit-history', path: '/issues', keeps: ['crawl'] }`. `keeps` lists the
  parts after `?` that the tab takes along from the open address. A page below a tab names it in its route:
  `marks: 'history'`. A page that does neither stands for the only tab of its section, and has no row above it when the
  section has several. A page with a `when` has its tab only for the people it is for. The names of areas and tabs stand
  in `packages/shell/src/texts/areas.ts` and the drawings of the areas in `area-icons.ts` of the shell, so an entry
  brings neither.
- `headingActions` puts one button beside the heading on the pages of an area: `{ area: 'research', section: 'research',
  label: 'research', icon: 'search' }`. An area has one at most, and the page the button opens shows none. An area
  without one shows none, so a button is declared again for each area it belongs to.
- `homeBlocks` are the parts of the first page of a project, one feature for each: `{ id: 'goal', view: () =>
  import('./goal.tsx') }`. The ids and their order stand in `packages/contract/feature/src/positions.ts`. A block gets
  the project and its address, reads its own data, loads alone and fails alone, and draws nothing while it has nothing
  to say. `overviewCards` stand below the figures and follow the period a person chose there.
- `ownQuestions` are the questions Pinler answers itself, without a language model. The chat lists what every feature
  brings and draws the answer in the conversation. An answer is plain: paragraphs, and lists whose rows hold a link, a
  `small` line and a button. Whatever costs money shows its price there and waits for a yes.
- Screens are default exports, loaded lazily (`view: () => import('./page.tsx')`).
- A viewer gets every page and every figure, and nothing that changes anything: no form, and no button the server would
  refuse. `<ForEditors>` from `@ever-pinler/contract-feature/view` goes around it, `<ForOwners>` around what only owners
  change, and `createMayChange()` answers the same in code. With `first` a viewer reads who can start what an empty page
  has none of. The frame says once, under the title, that they only read. A page that only starts something has
  `when: { role: 'editor' }` in its route. `apps/app/tests/e2e/readers.spec.ts` opens every page as a viewer and lists
  the few buttons that stay.
- A feature keeps its styles in a `*.module.css`, as `packages/features/platform/src/platform.module.css` does. A global
  class is only one the kit lists (`tools/check-kit-classes.mjs`).

The app takes the feature with its import and its place in the list of `apps/app/src/features.ts`, the only file that
names features, and one dependency in `apps/app/package.json`. The test `apps/app/src/features.test.ts` pins that list,
with the settings sections and account links it adds, so the id of the new feature goes into what it expects too.

`tools/check-web-boundaries.mjs` refuses a feature that imports another feature or the shell, a call to the API that
does not come from `packages/runtime/api-client`, a text a person reads that stands outside a catalogue, and a row of
pages that a feature draws itself.

**The calls of a page.** `just openapi` also writes a client of the API document into
`packages/runtime/api-client/src/generated` (`packages/runtime/api-generator`). On `develop` the client package gives
that folder out under no name yet, so no feature imports it. An entry that gives it out as
`@ever-pinler/runtime-api-client/api`, with a call for each operation that is open to a browser, is being added. Until
it is there the example feature takes its calls from a client made for it: `packages/features/platform/src/parts.ts`
imports `@ever-pinler/runtime-api-client/platform`, generated from `packages/runtime/api-client/src/platform/document.json`,
a document kept by hand in the client package. A new module whose page calls its operations does the same: its own
document there, its line in `clients` of `packages/runtime/api-generator/src/client-folder.ts` and its line in the
`exports` of `packages/runtime/api-client/package.json`.

Data is read with `query` and changed with `mutation` from `@ever-pinler/runtime-data`, as in
`packages/features/platform/src/parts.ts` and `packages/features/platform/src/part-row.tsx`.

A page that has to work without a script and without a session, such as the page a badge in a README leads to, is
written by the server instead: `Module::pages()` returns `PublicPages` with the address and the handler of each one,
and the front door serves them before the addresses of the app. Such a page brings its own `Content-Security-Policy`,
which the door keeps, escapes every text it writes, and answers not found the way its operation does.
`crates/modules/submissions/src/http/listed.rs` is the example.

## 12. The tests every module owes

The tests of `platform` are in `crates/modules/platform/tests/platform` and `crates/modules/platform/src/checks/tests.rs`. Each kind below has
its example there.

| Test | What it proves | Example |
|---|---|---|
| the module fits together | `module_problems` is an empty list | `the_module_fits_together` in `crates/modules/platform/tests/platform/installation.rs` |
| the isolation probe | no workspace reads or changes the rows of another, through every store function | `no_workspace_sees_or_changes_the_checks_of_another` in `crates/modules/platform/src/checks/tests.rs` |
| the data plan | export, move and erase of a workspace touch its rows and no others | `the_checks_go_with_their_workspace` in `crates/modules/platform/tests/platform/life.rs` |
| who may call what | every kind of caller gets the right answer or the right refusal | `crates/modules/platform/tests/platform/access.rs` |
| golden answers | each operation answers exactly the JSON the page and the agents read | `the_modules_are_listed_with_why_one_stays_on` in `crates/modules/platform/tests/platform/switches.rs` |

**The probe.** `Probe::start(&database, fill)` fills the tables for two workspaces and checks the row policy of each.
Then every store function is handed in: `probe.read(name, f)` and `probe.write(name, f)`. The probe runs them for one
workspace, with the rows of the other one there and gone, as the role that owns the tables and as the role the server
runs as, and fails when an answer depends on the other workspace or a row of the other one changes. A function that
takes an id also gets the ids of the other workspace, from `probe.ids_of_the_other(&TABLE)`. The probe first makes a
query without the filter on purpose and fails if it does not notice (`crates/db/src/testing/probe.rs`).

```rust
let database = TestDatabase::migrated(PlatformModule.migrations()).await;
let add = async |txn: &TenantTxn| begin(txn, &PLUGIN, SystemIds.next(), TEST_NOW).await;
let probe = Probe::start(&database, add).await.expect("no leak");
let theirs = probe.ids_of_the_other(&TABLE).await.expect("the check of the other one")[0];
probe.read("the checks", all).await.expect("no leak");
```

**The statements.** `database.app_naming_workspaces()` gives the connections a module works with and a reader of what is
sent over them. A test that keeps the reader ends red when a statement asks a table with data of workspaces and does not
name the workspace (`crates/db/src/testing/named.rs`). Every test of `research` with a database works this way.

**The database.** Tests use a real Postgres. `TestDatabase::migrated(sets)` from `ever_pinler_db::testing` gives each test
a database of its own, copied from a form that is migrated once per test program, and fails when the tables differ
from what the sets declare (`crates/db/src/testing/mod.rs`, `crates/test-utils/src/database.rs`). A test that needs a
database fails when there is none and never skips (`tools/check-no-skips.mjs`). `ROLES` holds both roles, for a test
that runs once as each.

`just db` starts the test servers, Postgres 18 and 19; it needs `PINLER_TOOLCHAINS`, the folder that holds them. The
`just` recipes pass `PINLER_TEST_DATABASE_URL` with a default, and a plain run of one crate's tests needs it set.

**Golden answers.** A module's own tests compare whole answers with `serde_json::json!` values, so a changed field
name or sentence fails. A ported module has two more sources:

- `tests/golden/api/<area>.jsonl` holds requests and answers recorded from the old API. `node tools/check-recorded.mjs`
  compares them with the new API document; an operation whose row is closed may differ in nothing, unless a row of
  `port/api-changes.csv` says why.
- A function taken from the old code is compared with the cases the old function answered, in
  `tests/golden/<folder>/<name>.json`, through `crates/libs/golden-cases` (see its crate documentation).

**The floors.** `tools/test-floors.json` holds the lowest number of tests each crate may have, and a number never goes
down. After new tests, `just floor --write` raises the numbers, and the file is committed with the tests.
Tests that move to another crate are written down in `tools/test-moves.json`, and only then the number of the crate they
left may go down by as many.
`tools/check-no-skips.mjs` refuses a skipped or focused test.

## 13. The guards and what each refuses

`just guards` runs the checks of the repository with their self-tests: each guard first plants violations and must
refuse them, then checks the repository (`tools/guards.mjs`). `just verify` runs the gates of the Rust workspace:
format, guards, clippy in both builds, the Rust tests against Postgres, the server with test controls, the floors and
the dependency rules. The build, the type check and the tests of the web packages run under `pnpm verify`
(`scripts/verify.mjs`), beside the Rust checks in a container, and that is what the check of a pull request runs. A
module with a feature package passes both; `pnpm type-check` and `pnpm test` are the web half alone.

| Guard | Refuses |
|---|---|
| `check-crate-tiers` | an edge upwards, a module or plugin that depends on another, a wrong crate name, a cycle, test helpers in the product |
| `check-core-purity` | a database, a web client or a runtime in the core, the contracts or the shared libraries |
| `check-no-raw-sql` | the database driver outside the crates that open connections, SQL text outside migrations and a short list |
| `check-lock-clauses` | a lock clause outside the job queue |
| `check-entity-drift` | an entity that no table declaration names |
| `check-migration-lock` | a change to a migration that was released |
| `check-licence-headers` | a source file without its licence in its first lines |
| `check-no-skips` | a skipped or focused test |
| `check-tool-names` | a tool name that disappears from `contracts/tools/names.json` without its ledger row |
| `check-web-boundaries` | a feature that imports another feature, a hand-written API call, a text outside a catalogue |
| `check-kit-classes` | a global class of the web app outside the list in `packages/kit/ui/src/styles/classes.json`, or a listed class without its rule |
| `check-spec-strings` | a text a browser test of the web app looks for that stands in no catalogue, no `labels` of a feature and no sentence of the server |
| `check-words` | a text of the web app that says "campaign" and means anything but a message to a group of people, or "agent" and means a person. A text in the right meaning has its line in the check |
| `check-port-ledger` | a closed ledger row whose target or test does not exist (section 14) |
| `check-tested-texts` | a ported sentence that no test holds, for the specs the check names. A spec joins once every sentence of its own stands in a test |
| `check-data-files` | a YAML file in the `data` folder of a crate that does not fit the schema beside it (`pace.yaml` and `pace.schema.json`), a day in `read_on` that has not come yet. It names each row that was read more than 12 months ago |
| `check-recorded` | a ported operation whose answers differ from the recorded ones of the old API |
| `check-route-rules` | an operation at the method and path of an old one whose access rule differs from what the old guard read there (`contracts/auth/route-rules.json`) |
| `check-proof-makers` | a consent, the source of an address, a word of the person, a yes, a finished text or the pass of a run made outside of the crate that owns it, a call that belongs to one module, a plugin that reads a host of source code whose addresses may be kept |
| `check-one-way-out` | a second way for a mail to a person beside `delivery`: the contract of the mail services or a library for SMTP in another crate, the mail of the installation in a part that is not on its list, a host of `tools/mail-service-hosts.json` outside of its plugin, a tool of the catalog that sends mail. Two tools stand on a list until `delivery` answers for them |
| `check-test-floor` | fewer tests in a crate than its floor |
| `check-dependencies` | a dependency whose licence, source or advisories break `deny.toml` |
| `check-doc-drift` | a module, contract or plugin without its row in the tables of section 16 or of [plugins.md](plugins.md), a row that differs from its crate, a path in a guide that does not exist |

A new guard is a file `tools/check-<name>.mjs` on the frame `tools/lib/guard.mjs`, with its name in one of the two
lists of `tools/guards.mjs`; a guard that stands in no list is refused.

## 14. The ledger rows a ported module closes

The ledger in `port/` lists every thing of the old code, one row each: `files.csv`, `operations.csv`, `tools.csv`,
`pages.csv`, `sections.csv`, `jobs.csv`, `texts.csv`, `limits.csv`, `settings.csv`, `columns.csv` and `tests.csv`.
Every row has an owner (the spec that ports it) and a status:

| Status | Means | Needs |
|---|---|---|
| `open` | not ported yet | |
| `ported` | lives in the new code | `target`: the files that do the work now; `proof`: the tests that show it |
| `replaced` | the same result is reached another way | target, proof, and after ` \| ` a sentence on the new way |
| `not needed` | internal to the old stack | only a sentence, saying why |

A proof names a test as `path/to/test.rs` or `path/to/test.rs::name of the case`; several are separated by `;`.
`node tools/check-port-ledger.mjs` refuses a row without an owner, a closed row whose target or test does not exist or
still waits for another spec, a case name that is not in its file, a status that needs a sentence and has none, and a
row that claims more than the repository holds: a closed operation that is not in the API document, a closed tool that
is not in `present`, a closed setting or text that stands in none of its target files.

`docs/port-status.md` is made from the ledger and shows the open rows per spec. After changing the ledger, run
`node tools/port-status.mjs`; the guard fails while the page is older than the ledger.

A module's pull request closes its rows in the same change as the code, and the port is finished when no row is open.

## 15. Checklist of a new module

1. Crate in `crates/modules/<id>`, the four places of the wiring set (section 2).
2. `Module` with its manifest; `module_problems` empty.
3. Each table: `TableDecl` with its entity, a migration with `create_workspace_table` and an index that starts with
   `workspace_id`, a data plan that covers it, the isolation probe.
4. Each operation: `#[utoipa::path]`, its access rule, its tool note or exemption, its golden answer in a test. A tool
   that changes something also says which record it changes and how that is taken back (section 9).
   `.browser_too()` only on what a page of the module calls, and the test that lists those operations (section 6).
5. Events in the contract crate, audit entries, jobs, tasks, consumers and services declared on the trait.
6. `just openapi`, and the result committed with the change.
7. The feature package, its texts, its place in `apps/app/src/features.ts` and in what `apps/app/src/features.test.ts`
   expects; while the generated client has no entry, the document its page calls in the client package (section 11).
8. `just floor --write`, then `just verify`, and `pnpm verify` when the module has a feature package (section 13).
9. For a ported module: the ledger rows closed (section 14).

## 16. The modules and contracts of this repository

`node tools/check-doc-drift.mjs` compares these two tables with the members of `Cargo.toml`, the crate folders and the
`name` in each crate's `Cargo.toml`. "In the build" means that `crates/api/src/compose.rs` names the module. A new
module or contract adds its row in the same pull request.

| Folder | Crate | In the build | What it does |
|---|---|---|---|
| `crates/modules/agents` | `ever-pinler-mod-agents` | no | assistants that do the work of a plan inside limits: so far the rules without a table, which are what a plan may hold, what it costs at most, which addresses may be opened and what never leaves Pinler |
| `crates/modules/alerts` | `ever-pinler-mod-alerts` | yes | the rules of a project that say which kinds of alert it hears about and where, one alert for each enabled rule when an event of its kind comes, the inbox of a project with reading and paging, and the projects of every workspace with an enabled rule of a kind |
| `crates/modules/audits` | `ever-pinler-mod-audits` | yes | crawls the site of a project in rounds that go on after a restart, finds its problems with the rules that are on, compares them with the crawl before and counts the health of the site |
| `crates/modules/chat` | `ever-pinler-mod-chat` | yes | conversations of a person with a model that does the work with the tools of Pinler in their own rights, and asks first before a step that may cost money or stands for the person's word |
| `crates/modules/connections` | `ever-pinler-mod-connections` | yes | the providers page: the suppliers of research and every plugin a workspace keeps keys for, their keys saved and removed through the host and never read back, and what the last check of each account found. Which model does which kind of work, in the workspace and in a project, with the list of models that may be used and the prices an owner wrote |
| `crates/modules/content` | `ever-pinler-mod-content` | yes | what the articles of a project cover and avoid, for whom they are written and how often, the headlines planned for them and the order they are written in, the articles with their versions and approval, and what the site shows |
| `crates/modules/delivery` | `ever-pinler-mod-delivery` | yes | the one way out for mail to the people of a project; so far the tables of who writes, of the domains they write from and of what a project chose, and the list "do not write", which it answers other modules from and whose operations show it, ask it, add to it and let an owner lift an entry; with their export, erasure and move |
| `crates/modules/identity` | `ever-pinler-mod-identity` | yes | accounts, the ways to sign in, sessions, visitors without an account, the demo |
| `crates/modules/inbox` | `ever-pinler-mod-inbox` | yes | the conversations of a project with people, one for each person and record: what they answered, whose turn it is, how each answer was sorted; so far its tables with their export, erasure and move |
| `crates/modules/mentions` | `ever-pinler-mod-mentions` | yes | the questions a buyer asks answer engines before they know the product, saved whole with the competitors, suggested from the research of the project and asked on a schedule after a preview of its cost; the pages answers cited for the project, and a reading of one from its own site that says whether it links or names the product and its competitors |
| `crates/modules/overview` | `ever-pinler-mod-overview` | yes | how the projects of a workspace are found: clicks, impressions and positions in search, the answers that name each brand and where its keywords stand, one project day by day and all of them side by side; it keeps nothing and asks `site-data.figures@1`, `visibility.named@1` and `research.data@1`, each of which may be missing |
| `crates/modules/people` | `ever-pinler-mod-people` | yes | the people of a workspace: one id for each address and each login behind a mark nobody can read, what each project knows about them, and where that comes from; so far the tables with their export, erase and move, and no page or operation |
| `crates/modules/platform` | `ever-pinler-mod-platform` | yes | shows what runs here, and lets an owner switch, set and connect the modules and plugins of a workspace |
| `crates/modules/projects` | `ever-pinler-mod-projects` | yes | the projects of a workspace with the time zone each one goes by, and the proof that a person runs the site of a project |
| `crates/modules/public-tools` | `ever-pinler-mod-public-tools` | yes | the free tools anyone can run without an account, from the website, the API or an agent: checks of texts, pages and robots files, titles by the model of the operator, with a limit for each caller, one for all of them and a total for the day |
| `crates/modules/reports` | `ever-pinler-mod-reports` | yes | reports of a project made of its classified answers, grouped as a definition says, with the stored evidence behind each group, the views of reports people saved, and the reports of an agency over the counts its clients approved, with links for readers without an account |
| `crates/modules/research` | `ever-pinler-mod-research` | yes | runs of a research supplier for a project, started at once and asked in a job that reserves the month's units first, their findings and the actions they advise, the brief of a completed run, what a run is planned to use and what its series cost before, schedules that repeat a run through a chain of due jobs, the watchlist of checks a project keeps, rank watches of found keywords among them, and the figures of its overview, which each completed run adds as rows once; other modules read what is stored through `research.data@1`, and start, record and follow runs through `research.runs@1` |
| `crates/modules/signals` | `ever-pinler-mod-signals` | no | the kinds of signals about companies, pages, products and numbers: where each is read, what is kept of it, and its sentences |
| `crates/modules/site-data` | `ever-pinler-mod-site-data` | yes | search and visit data from connected accounts, plus [public social reports](social.md) for a project and its competitors |
| `crates/modules/submissions` | `ever-pinler-mod-submissions` | yes | the product profile of a project, the catalog of lists, registries, directories and launch sites, the weekly look for new ones and the ones the workspace proposes for the catalog, the entries a person approves and sends, the campaign that paces them and its copies on other projects, one report for all projects, the report with its shared link and listing badge, the press releases a person approves with the news services to send them on and the pages they went live on, the journalists who wrote news articles, read from the articles' own pages, and the listings of a local business, each read against its name, address and phone number |
| `crates/modules/subscribers` | `ever-pinler-mod-subscribers` | yes | the lists people of a project join: it takes a sign-up from another module, such as a form, says who may get the mail of an audience and shows the proof of it, and notes who left, for every address the person has in the project. What each agreed to is kept with its text, moment and arrival, and the database lets nobody change it. It sends nothing itself |
| `crates/modules/templates` | `ever-pinler-mod-templates` | yes | the texts a project sends again and again: their drafts in each language, their saved versions, which the database lets nobody change, and who said yes to them |
| `crates/modules/toolbox` | `ever-pinler-mod-toolbox` | yes | finds, prices and runs the marketing, sales, people and search tools of the catalog, also for other modules (`toolbox.jobs@1`) |
| `crates/modules/usage` | `ever-pinler-mod-usage` | yes | what a workspace reserved of the month's metered units, for research and for each attempt of a writing model, counted in the transaction that starts a run, under the limit the operator sets in `PINLER_METERED_RUN_LIMITS` |
| `crates/modules/visibility` | `ever-pinler-mod-visibility` | yes | how answer engines speak of a brand: named or not, in which place and tone, beside whom, from which pages |
| `crates/modules/workspaces` | `ever-pinler-mod-workspaces` | yes | members, invitations, and the keys people make for other programs |

| Folder | Crate | What it holds |
|---|---|---|
| `crates/contracts/audit-rule` | `ever-pinler-audit-rule-api` | the rules of a site audit (`audit.rule@1`), and a page as the audit read it: its answer, redirects, links, headings, text and marks for crawlers |
| `crates/contracts/audits-api` | `ever-pinler-audits-api` | the event of the module `audits`: a crawl ended, with its health and the number of its issues; and `audits.history@1`: which audits of a project completed, and which of them can be compared |
| `crates/contracts/catalog` | `ever-pinler-catalog-api` | the files of the catalog of tools: jobs, services, tools, examples, recipes, destinations and ready assistants, read from a folder or from the bundle, with their checks |
| `crates/contracts/events` | `ever-pinler-events-api` | the envelope of an event and the trait every typed event implements |
| `crates/contracts/identity-api` | `ever-pinler-identity-api` | what other modules ask about people: the session of a browser, who somebody is, a place for a visitor |
| `crates/contracts/identity-provider` | `ever-pinler-identity-provider-api` | the seam for signing in with an account people have elsewhere |
| `crates/contracts/platform-api` | `ever-pinler-platform-api` | the events of the module `platform` |
| `crates/contracts/projects-api` | `ever-pinler-projects-api` | what other modules ask about projects, the time zone each one goes by included |
| `crates/contracts/public-links` | `ever-pinler-public-links-api` | the links a module hands out that open one record without an account, opened by that module for the guard |
| `crates/contracts/connections-api` | `ever-pinler-connections-api` | what other modules ask about the accounts a workspace connected elsewhere, and where a person connects one. `connections.models@1`: which model a question goes to, with the rules for it |
| `crates/contracts/workspaces-api` | `ever-pinler-workspaces-api` | what other modules ask about workspaces: who may do what in one, and whose integration key it is |
| `crates/contracts/mail` | `ever-pinler-mail-api` | the message, addresses and result of a mail delivery |
| `crates/contracts/model` | `ever-pinler-model-api` | the requests and responses of a chat model |
| `crates/contracts/research-provider` | `ever-pinler-research-provider-api` | research requests and observations from a provider |
| `crates/contracts/page-rule` | `ever-pinler-page-rule-api` | the seam for rules that judge one page (`page.rule@1`): the rules of a plugin with those a person chooses, and the client a page audit asks them through |
| `crates/contracts/recommendation-rule` | `ever-pinler-recommendation-rule-api` | the seam for rules that say what to do about the findings of a run (`recommendation.rule@1`), asked one after the other once the run found them |
| `crates/contracts/site-source` | `ever-pinler-site-source-api` | the seam for a customer's own search rows, visits and index answers, read from the account the workspace connected |
| `crates/contracts/social-source` | `ever-pinler-social-source-api` | public profiles, posts and outgoing replies, one metered page per call |
| `crates/contracts/secrets` | `ever-pinler-secrets-api` | access to installation secrets by name |
| `crates/contracts/source-control` | `ever-pinler-source-control-api` | repository reads and changes |
| `crates/contracts/storage` | `ever-pinler-storage-api` | the names and contents of stored files |
| `crates/contracts/tool-runner` | `ever-pinler-tool-runner-api` | runs a described tool: the most a call can cost, the call, and long work asked about |
| `crates/contracts/webhook-delivery` | `ever-pinler-webhook-delivery-api` | delivery of a signed event to a site |
| `crates/contracts/alert-sink` | `ever-pinler-alert-sink-api` | the seam for alert channels (`alert.sink@1`): one alert as the bytes a channel has always received, its nine keys in their order, and their reading, which must agree; delivered, try later or never within 10 seconds; the id and name of a channel and its settings read at start; no workspace in the call; with the suite every channel passes |
| `crates/contracts/answer-engine` | `ever-pinler-answer-engine-api` | the seam for answer engines: the routes an engine serves, the price of a question, the answer as received |
| `crates/contracts/answer-history` | `ever-pinler-answer-history-api` | the seam for answers asked before: pages of stored answers of a project, with a cursor |
| `crates/contracts/visibility-judge` | `ever-pinler-visibility-judge-api` | the seam for the judge of answers: a verdict per company, each pointing at a passage of the stored text |
| `crates/contracts/visibility-api` | `ever-pinler-visibility-api` | what other modules ask the module `visibility`: the figures of a project, the pages engines cite, its prompts; and (`visibility.named@1`) how many stored answers name the brand of each of many projects over spans of time, and which companies the answers of one project name |
| `crates/contracts/submissions-api` | `ever-pinler-submissions-api` | what other modules ask the module `submissions`: the product profile of a project and the words a page shows when it lists the product |
| `crates/contracts/mentions-api` | `ever-pinler-mentions-api` | what other modules ask the module `mentions`: the name under which the pitches of a project are sent |
| `crates/contracts/destination` | `ever-pinler-destination-api` | a destination as the catalog describes it (its playbook), the change prepared for it that a person approves, with its problems and its hash, and `destination.method@1`: one way into destinations, which asks for what it needs and changes nothing by itself |
| `crates/contracts/research-api` | `ever-pinler-research-api` | what other modules ask the module `research` to do: start runs, record what Pinler observed as completed runs, read the state and the rank finding of runs, track and pause buyer questions, the figures and lists of a project; and the event `research.run.finished.v1` |
| `crates/contracts/research-data-api` | `ever-pinler-research-data-api` | what other modules read of the stored research of the module `research`: runs with their findings, cited sites and pages, readings of sites, classified answers and their buckets, page audits, every stored answer after a cursor, where the tracked keywords of many projects stood over spans of time |
| `crates/contracts/reports-api` | `ever-pinler-reports-api` | what other modules read of the module `reports`: the report of topic gaps of a project, the questions where answers cited a competitor and not the project, with their samples |
| `crates/contracts/content-api` | `ever-pinler-content-api` | what other modules ask the module `content`: headlines added to the plan of a project with their briefs, each through the gate of the plan, the skipped ones with their codes; and its events: an article went live, or came down |
| `crates/contracts/alerts-api` | `ever-pinler-alerts-api` | what other modules ask the module `alerts` (`alerts.rules@1`): each project of any workspace with an enabled rule of a kind of alert, once, with its workspace, asked by a task of the server and never for a workspace; with a fake read from a file |
| `crates/contracts/site-data-api` | `ever-pinler-site-data-api` | what other modules ask the module `site-data` (`site-data.figures@1`: search rows, visits, index states and checks, page clicks, a summary, the search sums of many projects over spans of days), with a fake and the suite both pass, and its events: a page that was in the index of a search engine at its check before is not now, and a connection's clicks of the last 7 settled days fell against the 7 before by more than the workspace setting |
| `crates/contracts/usage-api` | `ever-pinler-usage-api` | what other modules ask the module `usage`: the month of a workspace, and the reservation of the calls a run plans in the caller's transaction |
| `crates/contracts/turns-api` | `ever-pinler-turns-api` | what other modules ask the module `turns`, the list "Your turn": a row that waits for a person is opened, brought up to date and closed in the transaction of its record, and what somebody may decide is read; the form of each kind of row. A row about one person outside the workspace names them, and an erase of them takes it |
| `crates/contracts/ownership-proof` | `ever-pinler-ownership-proof-api` | the seam for ways to prove that a site belongs to a workspace (`ownership.proof@1`): the record or the tag the owner puts there, which holds the token of the project, and whether it stands there now, with one sentence when it does not; with a fake and the suite every way passes |
| `crates/contracts/people-api` | `ever-pinler-people-api` | what other modules ask the module `people`: somebody is found or made by an address or a login, read, changed, tagged and merged, and each project sees only what it learned itself; the proof for one personal letter; what the parts know about somebody, each with place and day, and the fields they declare for it (`people.field@1`) or answer for themselves, asked for many people at once (`people.own-fields@1`); the events that become a line in the history of a person (`people.timeline@1`); for owners the people of all projects; the rule that says who belongs to a group, with its pages and snapshots; eight events without a name or an address; the companies of a project; the hosts whose addresses are never kept (`data/hosts-without-addresses.json`) |
| `crates/contracts/attribution-api` | `ever-pinler-attribution-api` | the goals of a project and what brought their results (`attribution.goals@1`): how far each goal is, what came of a mail or a campaign, who reached it, the ways people came with what is not known as a row of its own, and "because of it" only for people who were divided by chance; what a module declares for that table (`attribution.way@1`) and about the steps of one person (`attribution.trail@1`); a number with its source or the reason why there is none; two events with ids only |
| `crates/contracts/signals-api` | `ever-pinler-signals-api` | what other modules ask the module `signals` (`signals.watches@1`): something is watched for a record of theirs, what it would cost first; what was found, each with its source and its day, never about a person; which companies had a signal, where "nobody watches it" is no "no"; the figures of a number, a day nobody could read is a gap; two events; and how a module offers a number of its own (`signals.own-number@1`) |
| `crates/contracts/approvals` | `ever-pinler-approvals-api` | what a person said yes to: the texts, the people, the sender and the pace under one fingerprint, who may say it, and the refusals of every module that asks for a yes; no service, the approval stays on the record of the module |
| `crates/contracts/templates-api` | `ever-pinler-templates-api` | what other modules ask the module `templates`: a text of theirs is saved as a version that never changes, a person says yes to it, and each person gets a finished message or the names of the missing fields; the blocks a text is made of; what a project looks like and how it speaks; two to four texts of a mail or a page are compared, with the result in words (`templates.comparisons@1`) |
| `crates/contracts/subscribers-api` | `ever-pinler-subscribers-api` | what other modules ask the module `subscribers`: a proof for each person who agreed to the mail of an audience, or the reason why there is none, whether a proof still holds right before a send, a word to leave, and everybody who is subscribed page by page; and (`subscribers.signup@1`) the texts people agree to and the one way to join, which tells nobody what came of it; seven events and what sites that listen call them |
| `crates/contracts/receivers-api` | `ever-pinler-receivers-api` | what a module says about an event that may leave Pinler (`receivers.outside-event@1`), with the checks at the start of the server and the table of all of them (`data/events-out.yaml`); what other modules ask the module `receivers` (`receivers.send@1`): one event of a step for one server of the workspace, in the transaction of the caller, and the receivers of a project with their host and what they get about a person |
| `crates/contracts/forms-api` | `ever-pinler-forms-api` | what other modules ask the module `forms`: the forms of a project with their address and their choices, what somebody sent and where they came from, how often a form was shown and filled in or why that is not measured, and the open form that lets people join an audience; two events |
| `crates/contracts/delivery-api` | `ever-pinler-delivery-api` | what other modules ask the module `delivery`: whom nobody writes to, on the levels of the workspace, a project and an audience, with who takes an entry back; what shows that a message may be sent, and the order in which it is asked about; the one way a mail leaves, and the question to its owner right before |
| `crates/contracts/emails-api` | `ever-pinler-emails-api` | what other modules ask the module `emails`: an e-mail for a record of theirs, one person added to it or taken out, its state, and its figures, each a number or the reason why there is none; the events of an e-mail |
| `crates/contracts/campaigns-api` | `ever-pinler-campaigns-api` | the plan of a campaign: what a module declares to bring a kind of row (`campaigns.part@1`) or a number that can be a goal (`campaigns.figure@1`), with the proof each part checks by itself before anything goes out; what other modules ask the module `campaigns` (`campaigns.activities@1`): a record is put into a draft or taken out, which campaign holds it, how it goes, and whether something that costs money may begin; five events |
| `crates/contracts/inbox-api` | `ever-pinler-inbox-api` | what other modules ask the module `inbox`: the conversations with people, the messages in them, the right to answer, how many answered, and whether anybody reads the answers; and how another part shows its records there (`inbox.elsewhere@1`, `ElsewhereDecl`) |
| `crates/contracts/automation-api` | `ever-pinler-automation-api` | what a module declares for automations: a `TriggerDecl`, something that can start one, with its event, its settings and whom it brings; an `ActionDecl`, something one can do, with what it sends, costs and sets off, and a step that is done once under its key; the service `automation.enrol@1` that lets a person in or takes them out, with its events; the service `automation.series@1` that runs the mails of a record of another module under one yes, which it asks for again before each mail, person by person, and with every change, with the event `automation.series.waits.v1` |
| `crates/contracts/toolbox-api` | `ever-pinler-toolbox-api` | what other modules ask the module `toolbox` (`toolbox.jobs@1`): the most a job can cost, a run of it under a key that is paid once, what came of up to 100 runs of a project, and whether tools may look for people here; the event that a run ended |
| `crates/contracts/mailbox` | `ever-pinler-mailbox-api` | the seam for a mailbox (`mailbox@1`): what it can do, the heads of new mails without their subjects, and a few mails read whole; nothing in the mailbox changes |
| `crates/contracts/agents-api` | `ever-pinler-agents-api` | what an assistant may do in each part (`agents.ability@1`) and what a person can narrow it to (`agents.reach@1`), the form of a plan and of a pack, starting and stopping a run for another module (`agents.runs@1`), and what is told of a run |
| `crates/contracts/mail-sender` | `ever-pinler-mail-sender-api` | the seam for a mail service that a workspace connects (`mail.sender@1`): one mail to one person, looking it up after a lost answer, the DNS records of a domain, the reports and mails in a request of the service, and the name of a mail server a person types |
| `crates/contracts/publish-target` | `ever-pinler-publish-target-api` | the seam for a site a workspace publishes articles on (`publish.target@1`): whose the account is, the post at a slug or with an id, a new post, an edit and the way back to a draft; a new post is made only after a look at its slug, so a lost answer makes no second one; a post somebody edited at the site, or one that has another slug by now, is never written over |
