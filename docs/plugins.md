# Writing a plugin

A **plugin** fills a **contract**: a trait whose inputs and answers are plain data. It owns no table and no route. It
reaches the world outside only through the **host handle** it is given, which holds exactly what it was granted. A
module calls the contract and never learns which plugin answered.

This guide follows the code on `develop`. Two pieces of it are the examples:

- `crates/plugin-api/tests/example_plugin.rs`, the smallest whole plugin: a contract, a manifest, a factory and one
  call to another server, with its tests.
- `crates/plugins/identity-fake`, a small plugin in a crate of its own. It fills the contract `identity-provider`
  of `crates/contracts/identity-provider` and passes its conformance suite.

A reference plugin to copy, a scaffold for new plugins and its check are not
built yet (section 12). Until then a new plugin starts as a copy of the example above.

Modules are in [modules.md](modules.md). What an operator can add without rebuilding, with the old stack, is in
[extensions.md](extensions.md).

## 1. Where a plugin sits

A plugin is a crate in `crates/plugins/<id>`, named `ever-pinler-plugin-<id>`, in tier T4 beside the modules
([modules.md](modules.md), section 1). `tools/check-crate-tiers.mjs` holds it to these rules:

- It depends on contracts and libraries only: `crates/core`, `crates/plugin-api`, the contract crates in
  `crates/contracts/<name>` (named `ever-pinler-<name>-api`) and `crates/libs/<name>`. A database, HTTP or runtime crate
  is refused with "a plugin gets this from its host handle".
- It never depends on a module or on another plugin: "modules and plugins meet through contracts and events, never
  directly".
- Only the composition root, `crates/api/src/compose.rs`, names it.
- A library from outside the workspace must stand in `tools/allowed-dependencies.json`: the list `everywhere`, or a
  line under `more` for this crate with the reason. The fake asks for `sha2` there.
- The code in `src/` never reads the environment, opens files, starts programs or opens connections. The patterns are
  in `tools/lib/pure.mjs`. Tests may use what they need.

The contract crates follow the same two last rules, through `tools/check-core-purity.mjs`.

## 2. The contract

A contract is written once with the macro `contract!` of `crates/core/src/contract.rs`. The one in
`crates/contracts/identity-provider/src/lib.rs`:

```rust
contract! {
    /// An account people have elsewhere.
    pub trait IdentityProvider = "identity-provider" @ 1, Contribution {
        /// What it is. It asks nobody.
        fn describe(Nothing) -> ProviderDescription as "describe", resend Safe;
        /// The address at the provider a browser goes to. It holds nothing a browser said besides the registration, and no
        /// secret of this installation.
        ///
        /// A provider whose addresses have to be read first reads them here, and again after a failure.
        fn start(Start) -> Url as "start", resend Safe;
        /// Exchanges the code for the person, or says why nobody came back.
        fn finish(Return) -> Result<Profile, ReturnRefused> as "finish", resend Never;
        /// Where the browser ends its session at the provider, for one that has such an address.
        fn sign_out(SignOut) -> Option<Url> as "sign-out", resend Safe;
    }
}
```

The declaration says the name and major version (`identity-provider@1`), the **seam kind**, and for each operation its
input, its answer, its name in the JSON form and whether a lost call may be sent again. `resend Never` marks a call
that could cost money or do the thing twice: once it may have arrived, it is not sent again. Every operation of
the contracts in this repository carries a doc comment, and the workspace lints warn on missing documentation
(`missing_docs` in `Cargo.toml`).

| Seam kind | How many | Who chooses |
|---|---|---|
| `Provider` | one per installation | the operator, with `PINLER_<SEAM>_PROVIDER` |
| `Contribution` | many side by side | each is on when it is in the build and switched on |
| `Connection` | many per workspace | the workspace, which connects its own account |
| `Service` | one module offers it to the others | see [modules.md](modules.md), section 10 |

The name of the provider variable comes from `ContractRef::provider_variable`: dots and dashes become underscores, and
the rest is upper case. A contract `search.property` is chosen with `PINLER_SEARCH_PROPERTY_PROVIDER`.

Every input and answer is owned data with a schema, so each contract has a **JSON form**.
`<dyn C as Contract>::endpoint(implementation)` turns an implementation into it, and `<dyn C as Contract>::remote(endpoint)`
turns it back into the trait. A test runs the plugin through both, so a plugin served by another process later behaves
the same. Only an operation of a `Service` may work in the transaction of its caller; the macro refuses it elsewhere,
and a doc test of `crates/core/src/contract.rs` proves that it does not compile.

A call fails with a `CallError` of one of three kinds (`Failure` in `crates/core/src/contract.rs`):

| Kind | Made with | Meaning |
|---|---|---|
| `Retry` | `CallError::retry(code, log)`, with `.wait(seconds)` | try again later; an operation marked `resend Never` answers it only while the call was not done, for example not reached or refused as busy |
| `Permanent` | `CallError::permanent(code, log)` | this call will never work |
| `Halt` | `CallError::halt(code, log)` | nothing with this account or plugin works until a person changes something |

An answer lost on the way (`CallError::answer_lost`) is a retry where a repeat is safe. For a `resend Never`
operation the contract turns it into the permanent `outcome_unknown`, because nobody knows whether the thing was done
(`Resend::settle`).

`not_offered(what)` in `crates/plugin-api/src/plugin.rs` is the permanent error for a part of a contract a plugin does
not fill.

A contract crate keeps its conformance suite behind a feature `testing`, which only tests turn on: `src/testing/` in
`crates/contracts/identity-provider`, with the optional dependency on `ever-pinler-test-utils`.

## 3. The plugin and its manifest

A plugin implements `Plugin` of `crates/plugin-api/src/plugin.rs`:

| Method | What it does |
|---|---|
| `manifest()` | what it is and what it asks for; never changes while the program runs |
| `register(registrar)` | one `registrar.provide::<dyn C>(factory)` for every contract it fills |
| `configured(host)` | a richer rule on its settings; the host has already checked variables and credentials; the sentence for a person in its failure stands on the providers page |
| `advice(host)` | one line for the log of the server at its start, when it works and the operator should know something all the same, such as a check that a setting turned off; it names the variable and never its value |
| `verify(host)` | asks the other service whether the saved credentials work |

The fake, from `crates/plugins/identity-fake/src/lib.rs`:

```rust
fn manifest(&self) -> Manifest {
    Manifest::plugin(
        PluginId::from_static("ever.identity.fake"),
        "Made-up accounts",
        "Signs made-up people in, for tests.",
        Version::new(0, 1, 0),
    )
    .provides::<dyn IdentityProvider>()
    .fake()
}

fn register(&self, registrar: &mut Registrar) {
    let provider = self.0.clone();
    registrar.provide::<dyn IdentityProvider>(move |_| Ok(Arc::new(provider.clone())));
}
```

The id of a plugin starts with a namespace (`ever.`); the id of a module has none. The builder of
`crates/plugin-api/src/manifest.rs` adds the rest:

| Method | What it declares |
|---|---|
| `.provides::<dyn C>()` | a contract it fills |
| `.offers::<dyn C>(vec![Offer::new(key, description)...])` | a contract it fills, with the offers within it, each with its form (`.fields`), what it costs (`.metering(Metering::PerRun)` or `PerCall`) and the fields that tell samples apart (`.sample_fields`) |
| `.uses::<dyn C>()`, `.requires::<dyn C>()` | a contract it calls itself, or one it does not work without |
| `.capability(...)` | what it asks to be allowed (section 4) |
| `.env(EnvVar::optional(name, sentence).secret())` | a variable it reads; the name starts with `PINLER_`, or the start stops with "<name> does not start with PINLER_", and `.kept_name()` is for a name operators already set |
| `.settings(vec![Field...])`, `.credentials(...)` | its form and its account; who fills them in depends on the seam (section 5) |
| `.slot(name)` | a named place of the web app it adds to |
| `.fake()` | it only pretends, for tests and demonstrations |
| `.phase(Phase::Preview)` | it may still change; `Stable` is the default, `Retiring` the last |
| `.stored_as(id)` | the older id that saved data names it by |

The manifest also says where the code comes from (`Layer`: compiled, operator module, endpoint), who answers for it
(`Trust`) and how calls reach it (`Transport`: builtin, HTTP, tool server, sandbox). A compiled plugin keeps the
defaults.

`Manifest::problems(platform)` lists what contradicts itself, and the server does not start with any of these:

- a format or a platform range that does not fit this version;
- a plugin id without a namespace;
- a name used twice among settings, credentials, variables, contracts, capabilities or offers;
- a credential that names an undeclared variable, a set of credentials with an unknown field, a capability that names
  an unknown setting;
- a secret that `secrets.read` does not name;
- a `Provider` with settings: it is built once for everybody, so "its values are variables and no settings of a
  workspace".

`registration_problems(&plugin)` adds what differs between the manifest and what `register` registered. At the start,
`Registry::problems` in `crates/plugin-host/src/registry.rs` runs both for every plugin, refuses two parts with one id,
and refuses a plugin from outside the build that was granted everything.

## 4. Capabilities and the host handle

**Capabilities are a closed list**, in `crates/core/src/capability.rs`. A manifest that names another one does not
read.

| Name | What it opens |
|---|---|
| `net.http` | calls to hosts: `Named(host)`, `Below(domain)`, `InSetting(name)` (the host of the address in this setting, credential or variable), `ProjectSite`, `PrivateSiteWhen(name)` (that site on the installation's own network too, while the operator sets this variable to `true`) |
| `net.tcp` | encrypted connections to mail servers, only for a plugin of the build: each rule names a server, as for `net.http` but never the site of a project, and its ports out of 465, 587, 2525, 993 and 143 |
| `secrets.read` | these credential fields or secret variables |
| `events.subscribe`, `events.publish` | these event types; not given by this host yet |
| `data.read`, `data.write` | these kinds of workspace data; not given by this host yet |
| `model.call`, `mail.send` | nothing yet: the host accepts both, and no part of the handle depends on them |
| `store` | small values of its own; not given by this host yet |
| `files.write` | files in the folder that the named variable holds: a variable the plugin declares with `.env(...)` and the operator sets |

**The host gives `net.http`, `net.tcp`, `secrets.read` and `files.write` today** (`is_given` in `crates/plugin-host/src/build.rs`).
A plugin that was granted `events.subscribe`, `events.publish`, `data.read`, `data.write` or `store` stops the start of
the server with "<id>: this host does not give <name> to plugins yet", and a plugin of the build is granted all it
declares, so one such plugin in the build stops the server for everybody. The test
`a_wish_this_host_cannot_grant_stops_the_start` in `crates/plugin-host/tests/host/main.rs` holds it. The host accepts
`model.call` and `mail.send` and they open nothing: a plugin reaches a model as a contract it names with
`.uses::<dyn C>()`, and mail to people is the work of the module `delivery` alone (section 11).

`files.write` takes its folder from a declared variable only. The manifest check also accepts the name of a setting
or of a credential field there, but those never yield a folder, and neither does a variable without a value: then
`host.folder()` answers `not_granted`. A file that must be whole or not at all, and never replaced, goes through `keep`:
it lies in a folder below the named one, and only the account of the server may read it.

Three gates open a capability: the manifest declares it, the operator grants it, and the plugin is on for the
workspace. A compiled plugin starts switched on until an owner switches it off, and the plugin the operator chose as a
provider cannot be switched off (`crates/plugin-host/src/host.rs`). A plugin of the build gets everything it declares
(`Registry::plugin`). A plugin an operator installed
gets only what the operator allowed (`Registry::operator_plugin(plugin, allowed)`); only tests use that today.

A plugin never gets a database pool, an HTTP client or the environment. Its `HostHandle`
(`crates/plugin-api/src/host.rs`) holds what was granted, and each part that was not answers with the halt error
`not_granted`, which the plugin passes on with `?`:

| Call | Needs |
|---|---|
| `host.http()` | `net.http` |
| `host.wires()` | `net.tcp` |
| `host.store()` | `store`, which the host does not give yet: in a running server it answers `not_granted` |
| `host.events()` | `events.publish`, which the host does not give yet: in a running server it answers `not_granted` |
| `host.folder()` | `files.write` |
| `host.contract::<dyn C>()`, `host.contracts::<dyn C>()` | `.uses::<dyn C>()` in the manifest; the plugin gets a contract, never the plugin behind it. Of many side by side it also gets the id of each plugin, only to say in its result which one is missing |
| `host.settings::<T>()` | nothing: the settings of the workspace, checked and with every default filled in |
| `host.secret(name)` | for a secret field, its name in `secrets.read`; the host leaves the others out of the handle |
| `host.certificates()` | nothing: the certificates of `PINLER_EXTRA_CA_CERTS`, for a plugin that opens an encrypted connection of its own, such as mail; `host.http()` trusts them by itself |
| `host.workspace()`, `host.now()`, `host.env()` | nothing |

The calls out are guarded in `crates/plugin-host/src/outbound.rs`. A host that was not granted is refused, and so is
an answer that leads to one. A call that carries one of the plugin's secrets reaches the named hosts alone; the check
looks for the secret as it is, inside JSON, in a form body and in a basic login (`crates/plugin-host/src/given_secrets.rs`).
A secret shorter than 8 characters is not looked for, so such a value can reach a public host that is open only
because the site of the project was granted.
A host a workspace typed in is never granted beside a secret of the operator. The test
`a_plugin_reaches_only_the_hosts_it_was_granted` in `crates/plugin-host/tests/host/main.rs` holds these rules.

Every name is looked up in one of 128 places of the server process, and one workspace takes 16 of them at most
(`crates/fetch/src/shares.rs`), so a name server that never answers holds up nobody else. A plugin that asks 50 services
at once waits for about four answers of the name server, one after the other. A call that found no place before its time
was over ends with `Reason::NoPlace`, and nothing was sent.

**A service that sends mail is called through `delivery` alone**, which asks whether a person may be written to. Its
hosts stand in `tools/mail-service-hosts.json`. A plugin from outside the build that names one of them, and fills
neither `mail.sender` nor `mailbox`, keeps the server from starting. One that gets such a host from a setting is refused
when it calls it (`crates/plugin-host/src/mail_ways.rs`).

**`net.tcp` is for a language that is no HTTP**, the one of mail servers. `host.wires()` opens a connection that is
encrypted (`Wire` in `crates/plugin-api/src/wire.rs`), after the certificate was checked against the name of the server.
A server that begins openly gives a `PlainWire`: over it leave only a greeting and the questions for its abilities, for
the encryption and for the end, and `encrypt()` is the one way on, so no sign-in and no mail leaves over an open
connection. The server and the port must be granted, a server a workspace typed in is never granted beside a secret of
the operator, and one at a private address is refused before anything connects.

An operator names mail servers in their own network in `PINLER_MAIL_SERVERS_INSIDE`, as `mail.internal, 10.0.0.5`. Only
the operator's own workspace and the ones of teams reach them, never one that somebody made for themselves, a visitor or
the demo: many such servers take mail from every computer beside them without a password. Their certificates are checked
like all others, so the authority belongs in `PINLER_EXTRA_CA_CERTS`, and a server listed by its address needs a
certificate for that address.

One connection lives 60 seconds, takes 26 MB out and 1 MB back, unless the plugin asks for other limits. One workspace
has 5 connections and 2 look-ups at once in each server process, so it cannot hold up the mail of the others with a
server that is slow. One connection more waits a moment and is then refused with `Reason::NoPlace`, before anything
left; that is no word about the server, so a plugin answers `no_place` and the caller does not count it as a try. A
connection that nobody uses closes at the end of its time too, and gives its place back. `receive()` gives `None` for an
end and for a cut line alike, so an end before the last answer to a mail means that nobody knows whether it was taken. A
plugin from outside the build never gets `net.tcp`, also when an operator would allow it. The tests are
`crates/fetch/tests/client/wires.rs` and `crates/plugin-host/tests/host/wires.rs`.

## 5. Settings, credentials and secrets

The fields of a form are data (`crates/plugin-api/src/settings.rs`), so the web app draws every settings form and
account form itself (`packages/features/platform/src/settings-form.tsx` and `account-form.tsx`). No plugin needs a page.

- **Settings**: `Field::text`, `textarea`, `number`, `whole_number(name, label, min, max)`, `switch` and
  `select(name, label, Choices::Fixed(...))` or `Choices::FromHost(list)`; then `.required()`, `.placeholder(...)`,
  `.help(...)`, `.default(...)`.
- **Credentials**: `CredentialsSchema::new(vec![CredentialField::secret(name, label), CredentialField::plain(name,
  label)])`. `.optional()` makes a field one the account is complete without. `.or_variable("PINLER_...")` lets the
  operator give the whole installation that value. `.or_enough(&[...])` adds another set of fields that is enough.
  A plugin that fills two contracts with one account can need less of it for one of them: `.enough_for::<dyn C>(&[&["key"]])`
  in the manifest names the fields, and `configured_for` answers for that contract. The provider still counts as
  configured only with the whole account.

The example plugin asks for one secret, with a variable that stands in for it:

```rust
.env(EnvVar::optional("PINLER_EXAMPLE_KEY", "The key for every workspace.").secret())
.credentials(CredentialsSchema::new(vec![
    CredentialField::secret("apiKey", "API key").or_variable("PINLER_EXAMPLE_KEY"),
]))
.capability(Capability::Secrets(vec!["apiKey".into()]))
.capability(Capability::Http(vec![HostRule::Named("api.example.com".into())]))
.settings(vec![Field::whole_number("limit", "Meanings", 1, 10).default(3)])
```

**A workspace connects its own account only to a `Connection`, or to a `Contribution` that has settings**
(`takes_account` in `crates/plugin-host/src/installation.rs`). A `Provider`, or a `Contribution` without settings, is
built once for everybody and takes its credentials from variables, so each of its fields needs `.or_variable(...)`:
a field without one leaves it with "has no account" for good. There `savePluginAccount` is refused with "<title> takes
no account here: the operator sets it up for everybody." (`crates/module-api/src/parts.rs`), and the page draws no
account form.

**A secret is written and never read back.** An owner saves an account field by field with the operation
`savePluginAccount` (`PATCH /v1/platform/plugins/{id}/account`): a field not named keeps its value, and null empties
it. `removePluginAccount` deletes the account. The host seals it in the vault for that workspace, with the plugin id
inside the seal, so a row copied to another plugin opens for nobody (`crates/plugin-host/src/account.rs`). What comes
back is an `AccountView` (`crates/module-api/src/parts.rs`): the names of the fields that have a value, the values of
the plain fields, and when it was saved. The test `an_account_is_saved_field_by_field_and_never_shown` in
`crates/plugin-host/tests/host/saved.rs` holds this. An agent never carries a secret: its tool `connect_plugin` answers
with a link where a person enters it (`crates/modules/platform/src/agents.rs`).

**Whose account a call uses** (`crates/plugin-host/src/build.rs`): the one the workspace saved; without one, the one the
operator set in variables, for a workspace of the operator, of a team or of the demo; never for a personal or a visitor
workspace. The two are never mixed. `host.secret(name)` reads a field of that account, and without an account a
declared secret variable.

`verify` answers `Verified::Works`, `Refused` with a sentence for a person, or `NotSupported`. A person starts it, never
the host, and its answer is advice: it never refuses a saved account.

## 6. How the host builds and finds a plugin

`registrar.provide` gives the host a factory. When it runs depends on the seam (`is_shared` in
`crates/plugin-host/src/installation.rs`): once for a `Provider`, once for a `Contribution` without settings, and for
each use for a `Contribution` with settings and for every `Connection`. Each time it gets a handle with that
workspace's settings and account.

For a `Provider` the host takes the plugin `PINLER_<SEAM>_PROVIDER` names. Without that variable it takes the only one
that is set up and not a fake. With several, the start stops with "several plugins offer ...; choose one with ...". A
fake is never taken unnamed.

A module reaches plugins through its `ModuleContext` (`crates/module-api/src/context.rs`):

| Call | Answer |
|---|---|
| `cx.provider::<dyn C>()` | the one implementation of the installation |
| `cx.contributions::<dyn C>(&scope)` | every one that is on for this workspace, in a stable order, with those that could not be built |
| `cx.connected::<dyn C>(&scope, &id)` | one plugin with the account this workspace connected, built for this use |
| `cx.connected_as::<dyn C>(&scope, &id, account)` | the same with an account the workspace saved beside its first one |
| `cx.without_account::<dyn C>(&id)` | one plugin with nobody's account, on or off, for what reads only its input, such as the plan of a run |
| `cx.installation_contributions::<dyn C>()` | every `Contribution` of the installation, whatever a workspace switched on |
| `cx.operator_connections::<dyn C>()` | every `Connection` the operator has an account for, for what the installation does for itself and never for what a workspace asked for |
| `cx.plugins::<dyn C>(&scope)` | every plugin of a contract with its state, for a list a person chooses from |
| `cx.verify(&scope, &id)` | the check of the account |

Each question fits some kinds of contract only: `Question::fits` in `crates/module-api/src/directory.rs` says which, and a
question that does not fit is refused while the server is compiled. The host of the tests is asked through the same
code, so it cannot answer what a real host would leave without an answer.

When nothing answers, the error is an `Unavailable` (`crates/module-api/src/directory.rs`): `NotInstalled`,
`SwitchedOff`, `NotConnected` or `Failed`. No module calls a contract of a plugin yet; the tests in
`crates/plugin-host/tests/host` do. `platform` already calls `cx.verify` in its job `check-settings`
(`crates/modules/platform/src/checks/job.rs`), which an owner's save queues.

A plugin is wired in the same places as a module ([modules.md](modules.md), section 2), with one line in the function
`plugins` of `crates/api/src/compose.rs`, or in `research` there for what measures and what judges the findings:
`registry.plugin(...)`, behind a feature with its name.

## 7. Fakes

A real plugin has a fake beside it. The fake says `.fake()` in its manifest. The host reads that mark in one place:
where it chooses the plugin of a `Provider` seam, it never takes a fake unless the operator names it. A fake of another
seam stays out of the product by not being wired into its build. `crates/plugins/identity-fake` is one, for the
`Contribution` contract `identity-provider`: its `FakeProvider::visit` stands in for the whole other server, and a
test says who signs in there.

## 8. The tests every plugin owes

| Test | What it proves | Example |
|---|---|---|
| the manifest is sound | `Manifest::problems` and `registration_problems` are empty | `the_manifest_is_sound_and_matches_what_is_registered` in `crates/plugin-api/tests/example_plugin.rs` |
| the conformance suite | the plugin keeps every rule of its contract | `the_fake_keeps_the_rules_of_a_provider` in `crates/plugins/identity-fake/tests/conformance.rs` |
| the JSON form | the same answers through `endpoint` and `remote` | `it_keeps_them_through_the_json_form` there, `it_works_the_same_behind_the_json_form` in the example |
| without a grant | a plugin stops with `not_granted` and names the capability | `without_the_grant_it_stops_and_says_what_is_missing` in the example |
| the floor | the number of tests does not go down | a line in `tools/test-floors.json` |

A conformance suite is a set of functions over a `Bench`. The plugin's test writes the bench: it builds the plugin
with made-up settings and answers in place of the other server, so the suite never calls out. For
`identity-provider` the entry point is `conformance::provider(&bench)` in
`crates/contracts/identity-provider/src/testing/conformance.rs`. The test file of the fake also plants a mistake in
each rule and checks that the suite finds it (the tests whose names end in `_is_found`), so the suite itself is
proven.

## 9. The guards that look at a plugin

`node tools/guards.mjs` runs all but the floor, which `just floor` checks. `just verify` runs both, with the build and the tests.

| Guard | What it refuses in a plugin |
|---|---|
| `tools/check-crate-tiers.mjs` | a dependency on a database, HTTP or runtime crate, a module or another plugin; a library not on the list; code that reaches outside by itself |
| `tools/check-core-purity.mjs` | the same in a contract crate |
| `tools/check-licence-headers.mjs` | a file without its licence line |
| `tools/check-no-skips.mjs` | a skipped or ignored test |
| `tools/check-test-floor.mjs` | fewer tests than the floor |
| `tools/check-proof-makers.mjs` | a plugin for `source.control@1` whose host does not stand in the file of hosts whose addresses are never kept |
| `tools/check-one-way-out.mjs` | another way for a mail to a person than `delivery`: the contract of the mail services, a library for SMTP, a host of a mail service or `net.tcp` in a plugin that is not for it |
| `tools/check-doc-drift.mjs` | a plugin without its row in section 10, or a row that differs from its crate |

## 10. The plugins of this repository

`node tools/check-doc-drift.mjs` compares this table with the members of `Cargo.toml`, the crate folders and the
`name` in each crate's `Cargo.toml`. "In the build" means that `crates/api/src/compose.rs` names the plugin. A new
plugin adds its row in the same pull request. The contracts are listed in [modules.md](modules.md), section 16.

| Folder | Crate | In the build | Contract | What it does |
|---|---|---|---|---|
| `crates/plugins/alert-email` | `ever-pinler-plugin-alert-email` | yes | `alert.sink` | sends each alert of a project to the addresses the operator set, with the sender of alerts of the installation's mail |
| `crates/plugins/alert-file` | `ever-pinler-plugin-alert-file` | yes | `alert.sink` | writes each alert as one receipt, `<project>/<alert>.json`, into a folder of the operator; none is ever replaced |
| `crates/plugins/alert-slack` | `ever-pinler-plugin-alert-slack` | yes | `alert.sink` | posts each alert into one Slack channel, through the incoming webhook the operator set |
| `crates/plugins/alert-telegram` | `ever-pinler-plugin-alert-telegram` | yes | `alert.sink` | sends each alert as a plain message to one Telegram chat, from the bot the operator set |
| `crates/plugins/alert-webhook` | `ever-pinler-plugin-alert-webhook` | yes | `alert.sink` | posts each alert as its event, signed with the operator's secret, through the signed webhooks of the installation |
| `crates/plugins/audit-rules-core` | `ever-pinler-plugin-audit-rules-core` | yes | `audit-rule` | finds the problems of pages and sites a site audit reports, each with why it matters and how to fix it |
| `crates/plugins/identity-ever-id` | `ever-pinler-plugin-identity-ever-id` | yes | `identity-provider` | signs people in with Ever ID, over OpenID Connect |
| `crates/plugins/identity-facebook` | `ever-pinler-plugin-identity-facebook` | yes | `identity-provider` | signs in people who connected Facebook before, over OAuth 2.0; opens no account |
| `crates/plugins/identity-github` | `ever-pinler-plugin-identity-github` | yes | `identity-provider` | signs people in with GitHub, over OAuth 2.0 with a proof key |
| `crates/plugins/identity-google` | `ever-pinler-plugin-identity-google` | yes | `identity-provider` | signs people in with Google, over OpenID Connect |
| `crates/plugins/identity-linkedin` | `ever-pinler-plugin-identity-linkedin` | yes | `identity-provider` | signs people in with LinkedIn, over OAuth 2.0 |
| `crates/plugins/identity-fake` | `ever-pinler-plugin-identity-fake` | no | `identity-provider` | signs made-up people in, for tests |
| `crates/plugins/mail-fake` | `ever-pinler-plugin-mail-fake` | no | `mail` | keeps test messages in memory |
| `crates/plugins/mail-sender-fake` | `ever-pinler-plugin-mail-sender-fake` | no | `mail-sender` | keeps the mails it is given and sends none, loses an answer or refuses on request, and makes the requests of a service, for tests |
| `crates/plugins/mail-sender-postmark` | `ever-pinler-plugin-mail-sender-postmark` | yes | `mail-sender` | sends the mails of a workspace through its own account at Postmark, says "not known" after a lost answer, reads the reports of the service and the DNS records of a domain |
| `crates/plugins/mail-sender-resend` | `ever-pinler-plugin-mail-sender-resend` | yes | `mail-sender` | sends the mails of a workspace through its own account at Resend with a key that makes a repeated call the same mail, reads the signed reports of the service and the DNS records of a domain |
| `crates/plugins/mail-sender-smtp` | `ever-pinler-plugin-mail-sender-smtp` | yes | `mail-sender` | sends the mails of a workspace through its own mail server over an encrypted connection, at the ports 465, 587 and 2525; it cannot look a mail up and gets no reports |
| `crates/plugins/mail-sender-ses` | `ever-pinler-plugin-mail-sender-ses` | yes | `mail-sender` | sends the mails of a workspace through its own account at Amazon SES with calls signed for its region, reads the reports the service publishes to a topic after proving their signature, says yes to the one topic the account names, and puts together the DNS records of a domain |
| `crates/plugins/mail-sender-sendgrid` | `ever-pinler-plugin-mail-sender-sendgrid` | yes | `mail-sender` | sends the mails of a workspace through its own account at SendGrid with nothing added to them, reads the lists of reports whose signature is right and counts each report once, and the DNS records of a domain |
| `crates/plugins/mail-sender-mailgun` | `ever-pinler-plugin-mail-sender-mailgun` | yes | `mail-sender` | sends the mails of a workspace through its own account at Mailgun with nothing added to them, reads the signed reports of the service, each request once, and the DNS records of a domain |
| `crates/plugins/mailbox-fake` | `ever-pinler-plugin-mailbox-fake` | no | `mailbox` | shows the mails of a file as a mailbox and changes none, takes new ones in, refuses on request or forgets a place, for tests |
| `crates/plugins/mail-smtp` | `ever-pinler-plugin-mail-smtp` | yes | `mail` | sends messages through a configured mail server |
| `crates/plugins/model-fake` | `ever-pinler-plugin-model-fake` | no | `model` | replays recorded model responses in tests |
| `crates/plugins/model-anthropic` | `ever-pinler-plugin-model-anthropic` | yes | `model` | writes with the models of Anthropic through its messages interface, with tools, pictures, an answer held to a schema and the text streamed as it is written; stored as the old writing model `claude` |
| `crates/plugins/model-openai-compatible` | `ever-pinler-plugin-model-openai-compatible` | yes | `model` | writes with a model behind the chat interface many services share, at the address the account names: a hosted service, a router or a server of the workspace, such as one on this computer, with plain http only there; tools, pictures and the text streamed as it is written |
| `crates/plugins/ownership-dns` | `ever-pinler-plugin-ownership-dns` | yes | `ownership.proof` | proves that a site is yours by a text record of its domain with the token of the project |
| `crates/plugins/ownership-meta` | `ever-pinler-plugin-ownership-meta` | yes | `ownership.proof` | proves that a site is yours by a tag on its home page with the token of the project, read on that site alone |
| `crates/plugins/research-answer-services` | `ever-pinler-plugin-research-answer-services` | yes | `research-provider` | asks four services that answer from the web, each a plugin with a key of its own: Brave Answers, Exa Answer, Grok with web search and You.com Research; an answer keeps the sources the service names beside the words they stand behind |
| `crates/plugins/research-dataforseo` | `ever-pinler-plugin-research-dataforseo` | yes | `research-provider` | runs eleven kinds of research at DataForSEO with the account of the workspace: related keywords, positions, links, the search footprint of a domain, competitors, two gaps, the answers of assistants, and the sources of a market with their history; reads a few keywords with the account of the operator, for the free keyword tool |
| `crates/plugins/research-fake` | `ever-pinler-plugin-research-fake` | no | `research-provider` | answers research requests from fixtures |
| `crates/plugins/research-page-audit` | `ever-pinler-plugin-research-page-audit` | yes | `research-provider` | audits up to 50 pages of the project's own site, or one pasted page, without any supplier: robots file, sitemaps, links, limits, and the findings of every page rule |
| `crates/plugins/research-answer-evidence` | `ever-pinler-plugin-research-answer-evidence` | yes | `research-provider` | reads an answer a person pasted: whether it names the brand, and which sources stand behind it |
| `crates/plugins/research-google` | `ever-pinler-plugin-research-google` | yes | `research-provider`, `site-source` | reads what Google counted for the sites of a workspace: clicks and impressions of Search Console by query and page, and sessions and active users of Google Analytics 4 by landing page; two plugins, each with an account of its own whose property has to cover the site of the project; a project takes a property from the list of the same account for its own search rows, visits and index answers |
| `crates/plugins/research-prism` | `ever-pinler-plugin-research-prism` | yes | `research-provider` | asks the Prism gateways the operator set up, each a plugin with a key of its own: the businesses of a place with their websites, positions and reviews, and the newest discussions about a topic in forums; only the operator says at which address a gateway stands |
| `crates/plugins/research-searchapi` | `ever-pinler-plugin-research-searchapi` | yes | `research-provider` | asks SearchApi for the position of a project in the organic results of Google and of a place on its maps, seen from one point or nine, for the AI answers of Google, ChatGPT and Gemini with their sources, and for the phrases Google suggests; a result behind a redirect gets the address of its page |
| `crates/plugins/research-serpapi` | `ever-pinler-plugin-research-serpapi` | yes | `research-provider` | asks SerpApi for the position of a project in the organic results of Google, for the AI answers of Google with their sources, and for the phrases Google suggests; a paid search is sent once, and an unfinished one is read from the archive of the supplier |
| `crates/plugins/rule-fake` | `ever-pinler-plugin-rule-fake` | no | `page-rule`, `recommendation-rule` | judges pages and results by rules written in a file, for tests |
| `crates/plugins/rule-answer-structure` | `ever-pinler-plugin-rule-answer-structure` | yes | `page-rule` | finds the questions among the headings of a page and those without an answer below them |
| `crates/plugins/rule-structured-page` | `ever-pinler-plugin-rule-structured-page` | yes | `page-rule` | tells which fields of the articles, questions and answers in the structured data of a page hold a text; runs only when a person chose it |
| `crates/plugins/rule-broken-inbound-links` | `ever-pinler-plugin-rule-broken-inbound-links` | yes | `recommendation-rule` | says what to do when a supplier counted broken links to the site |
| `crates/plugins/secrets-env` | `ever-pinler-plugin-secrets-env` | no | `secrets` | reads configured secrets from the environment |
| `crates/plugins/site-source-bing` | `ever-pinler-plugin-site-source-bing` | yes | `site-source` | reads the clicks, impressions and positions of the customer's own sites at Bing Webmaster Tools: the pages of the top queries of each day, and the totals of every query |
| `crates/plugins/site-source-fake` | `ever-pinler-plugin-site-source-fake` | no | `site-source` | gives made-up search rows, visits and index answers from a file, for tests |
| `crates/plugins/site-source-matomo` | `ever-pinler-plugin-site-source-matomo` | yes | `site-source` | reads the visits of the customer's own sites at Matomo, on Matomo Cloud or their own instance, from the visits log by entry page, referrer type and host, with goals and revenue |
| `crates/plugins/site-source-plausible` | `ever-pinler-plugin-site-source-plausible` | yes | `site-source` | reads the visits of the customer's own sites at Plausible, in the cloud or on their own instance, by entry page, channel and the host they came from |
| `crates/plugins/site-source-posthog` | `ever-pinler-plugin-site-source-posthog` | yes | `site-source` | reads the sessions of the customer's own sites at PostHog, in its US or EU cloud or on their own instance, by entry page, channel and the domain that referred them |
| `crates/plugins/site-source-umami` | `ever-pinler-plugin-site-source-umami` | yes | `site-source` | reads the visits of the customer's own sites at Umami, in its cloud or on their own instance, by entry page and the domain that referred them |
| `crates/plugins/social-treg` | `ever-pinler-plugin-social-treg` | yes | `social-source` | reads public profiles and posts on X, Instagram, TikTok, YouTube, Facebook and LinkedIn, plus outbound replies on X, with a Treg team token. Each request carries a maximum price. Verifying the token reads the account without buying a page. |
| `crates/plugins/cms-ghost` | `ever-pinler-plugin-cms-ghost` | yes | `publish-target` | puts articles on a Ghost site and keeps them current, with a token of five minutes signed with the key of a custom integration; each edit names the version it changes |
| `crates/plugins/cms-wordpress` | `ever-pinler-plugin-cms-wordpress` | yes | `publish-target` | puts articles on a WordPress site and keeps them current, with an application password, copies each cover to the site once, and quotes square brackets, so no shortcode in an article runs |
| `crates/plugins/source-fake` | `ever-pinler-plugin-source-fake` | no | `source-control` | keeps test repositories in memory |
| `crates/plugins/source-github` | `ever-pinler-plugin-source-github` | yes | `source-control` | reads lists on GitHub with the operator's optional read token, and opens the pull requests and issues a workspace approves with the token it connected |
| `crates/plugins/storage-fs` | `ever-pinler-plugin-storage-fs` | no | `storage` | stores files in a configured folder |
| `crates/plugins/tools-fake` | `ever-pinler-plugin-tools-fake` | no | `tool-runner` | runs described tools from the examples of a catalog, without any network |
| `crates/plugins/tools-http` | `ever-pinler-plugin-tools-http` | yes | `tool-runner` | runs any described tool through the guarded client, inside the origins of its service |
| `crates/plugins/tools-native-domain` | `ever-pinler-plugin-tools-native-domain` | yes | `tool-runner` | our own keyless domain tools: registration data from the registry, and the SPF, DMARC and DKIM records with what to fix |
| `crates/plugins/tools-native-email` | `ever-pinler-plugin-tools-native-email` | yes | `tool-runner` | our own keyless check of email addresses: form, existing domain, throwaway domain, role address, twice in the list; no mailbox is contacted |
| `crates/plugins/tools-mcp` | `ever-pinler-plugin-tools-mcp` | yes | `tool-runner` | runs the tools a workspace describes on its own tool server, over the streamable HTTP of the Model Context Protocol, inside the address of its service |
| `crates/plugins/webhooks-http` | `ever-pinler-plugin-webhooks-http` | yes | `webhook-delivery` | delivers signed requests through the guarded client |
| `crates/plugins/answer-fake` | `ever-pinler-plugin-answer-fake` | no | `answer-engine` | answers questions from a file of made-up routes and answers |
| `crates/plugins/answer-anthropic` | `ever-pinler-plugin-answer-anthropic` | yes | `answer-engine` | asks the models of Anthropic through its messages interface, with its web search told the country of the market and showing its queries |
| `crates/plugins/answer-gemini` | `ever-pinler-plugin-answer-gemini` | yes | `answer-engine` | asks the Gemini models through their content-generation interface, with grounding in Google Search that shows its queries |
| `crates/plugins/answer-mistral` | `ever-pinler-plugin-answer-mistral` | yes | `answer-engine` | asks the models of Mistral through the chat interface, each told the country and the language of the market |
| `crates/plugins/answer-openai-compatible` | `ever-pinler-plugin-answer-openai-compatible` | yes | `answer-engine` | asks hosted suppliers, a router, makers of models in China and a server of the workspace through the chat interface they share; each supplier is one preset file with its routes and prices |
| `crates/plugins/answer-perplexity` | `ever-pinler-plugin-answer-perplexity` | yes | `answer-engine` | asks Perplexity through its responses interface; every route searches the web told the country, shows its queries and reports its cost |
| `crates/plugins/answer-xai` | `ever-pinler-plugin-answer-xai` | yes | `answer-engine` | asks the Grok models of xAI through its responses interface, with its web search told the country of the market |
| `crates/plugins/history-file` | `ever-pinler-plugin-history-file` | no | `answer-history` | reads answers asked before from an export file |
| `crates/plugins/history-pinler-api` | `ever-pinler-plugin-history-pinler-api` | yes | `answer-history` | reads the answers of the live app's runs and schedules through its public API with a read-only key, oldest first, so an import keeps in step with it |
| `crates/plugins/destination-fake` | `ever-pinler-plugin-destination-fake` | no | `destination` | a way into one made-up destination, for tests: what it serves stands in a file, and it asks for the rest |
| `crates/plugins/destination-github` | `ever-pinler-plugin-destination-github` | yes | `destination` | lists on GitHub: prepares a line, a file or an issue, and opens the pull request or the issue a person approved, through `source.control@1` |
| `crates/plugins/destination-mcp-registry` | `ever-pinler-plugin-destination-mcp-registry` | yes | `destination` | looks a server up in the official registry of MCP servers; the maker's own agent publishes it |
| `crates/plugins/destination-web-form` | `ever-pinler-plugin-destination-web-form` | yes | `destination` | sites with a form or a route for agents: a person or their agent sends the entry, and Pinler looks after the page the site then shows |
| `crates/plugins/judge-fake` | `ever-pinler-plugin-judge-fake` | no | `visibility-judge` | rules on answers by cue words written in a file |
| `crates/plugins/judge-names` | `ever-pinler-plugin-judge-names` | no | `visibility-judge` | counts every place a tracked name stands as a mention, without a model |

## 11. The two seams of mail

Mail of the people of a project leaves and comes back through two `Connection` seams. A workspace connects its own
account, and one plugin may fill both when that is one account:

| Contract | Crate | Does | Asked by |
|---|---|---|---|
| `mail.sender@1` | `crates/contracts/mail-sender` | sends one mail to one person, looks it up after a lost answer, reads what the service reports later | the module `delivery` alone |
| `mailbox@1` | `crates/contracts/mailbox` | reads the heads of new mails, and a few mails whole; it writes nothing and marks nothing as read | the module `inbox` alone |

The seam `mail` (`crates/contracts/mail`) is another one: a `Provider` for the mail of the installation itself, such as
signing in.

A first plugin for `mail.sender@1`, whole (`crates/contracts/mail-sender/tests/first_plugin.rs`, where it runs through the
suite of the seam):

```rust
/// The plugin: what it is, the account it asks for, and the one host it reaches.
struct FirstMail;

#[async_trait]
impl Plugin for FirstMail {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("example.first-mail"),
            "First Mail",
            "Sends the mails of a project with your own account.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn MailSender>()
        .credentials(CredentialsSchema::new(vec![CredentialField::secret(
            "apiKey", "API key",
        )]))
        .capability(Capability::Secrets(vec!["apiKey".into()]))
        .capability(Capability::Http(vec![HostRule::Named(
            "api.mail.example.com".into(),
        )]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn MailSender>(|host| Ok(Arc::new(Account(host))));
    }
}

/// The account of one workspace at the service.
struct Account(HostHandle);

#[async_trait]
impl MailSender for Account {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SenderDescription> {
        Ok(description())
    }

    async fn domain(&self, _: &Call, _: DomainAsk) -> Answer<DomainState> {
        let records = Vec::new();
        Ok(DomainState {
            verified: true,
            records,
            note: None,
        })
    }

    async fn send(&self, _: &Call, mail: Outgoing) -> Answer<SentMail> {
        mail.check(&description())?;
        let url = "https://api.mail.example.com/v1/mails".parse();
        let url = url.map_err(|_| CallError::permanent("bad_address", "the address of the API"))?;
        let key = self.0.secret("apiKey")?.reveal();
        let request = HttpRequest::new(Method::Post, url)
            .header("authorization", format!("Bearer {key}"))
            .json(&json!(mail)); // This service takes a mail in our form. Most want one of their own.
        let answer = self.0.http()?.send(request).await?;
        if !answer.is_success() {
            return Err(refused(&answer));
        }
        let number = mail.message_id.as_str().to_owned();
        let service_id = ServiceId::new(number)
            .map_err(|_| CallError::outcome_unknown("the number is no id"))?;
        Ok(SentMail {
            service_id,
            message_id: mail.message_id,
        })
    }

    async fn find(&self, _: &Call, _: FindAsk) -> Answer<Found> {
        Ok(Found::CannotSay)
    }

    async fn read_callback(&self, _: &Call, _: RawRequest) -> Answer<CallbackRead> {
        Err(callback_refused("this service sends no requests"))
    }
}

/// What the service can do. What it cannot do is said here as well, so nobody asks for it.
fn description() -> SenderDescription {
    SenderDescription {
        streams: vec![Stream::Service, Stream::Bulk],
        reports: Vec::new(),
        callback: None,
        repeats: Repeats::NotSafe,
        look_up: LookUp::CannotSay,
        takes_mail_in: false,
        keeps_message_id: true,
        largest_mail: 10 * 1024 * 1024,
        most_a_second: Some(10),
        most_a_day: None,
        checks_domains: false,
    }
}

/// What an answer means for the sender. The log never repeats the words of the service.
fn refused(answer: &HttpAnswer) -> CallError {
    let log = format!("the service answered {}", answer.status);
    match answer.status {
        401 => failed(codes::LOGIN_REFUSED, log).person("Enter a new API key for First Mail."),
        // The service knows nothing at this place. That says nothing about the person who was to get the mail.
        404 => failed(codes::ACCOUNT_STOPPED, log)
            .person("First Mail does not know this account. Look there, then connect it again."),
        422 if is_about_the_address(answer) => failed(codes::RECIPIENT_REFUSED, log),
        422 => failed(codes::MESSAGE_REFUSED, log),
        429 => {
            let asked = answer.header("retry-after");
            let seconds = asked.and_then(|text| text.parse().ok()).unwrap_or(60);
            failed(codes::TOO_MANY_REQUESTS, log).wait(seconds)
        }
        _ => failed(codes::OUTCOME_UNKNOWN, log),
    }
}

/// Whether the service itself names the address as the reason, with a word of its own in the body.
fn is_about_the_address(answer: &HttpAnswer) -> bool {
    let body: Option<Value> = serde_json::from_str(&answer.text()).ok();
    body.is_some_and(|body| body["code"] == "address_refused")
}
```

What a plugin of this seam has to get right:

- **`mail.check(&description())` comes first.** It refuses what the service could not send, before anything leaves.
- **One mail goes out once.** `send` is marked `resend Never`. Where the answer may have been lost, the plugin says
  `outcome_unknown` and does not try again. `delivery` then asks `find`, and repeats only what `repeats` calls safe.
- **`CannotSay` is a good answer.** A wrong "not sent" makes a second mail.
- **A code says what to do.** `crates/contracts/mail-sender/src/failure.rs` lists all of them: try again, give this
  mail up, stop this sender until a person acts, or not known. The last but one needs a sentence for that person.
- **Two codes also put the address on "do not write":** `recipient_refused` and `recipient_blocked_there`. The plugin says
  them only where the service names the address as the reason, with a status or a word that means nothing else. A bare 404
  can be a wrong place or a closed account, so it stops the sender. Else one wrong setting blocks everybody the project
  writes to.
- **A service that takes the mail as bytes** gets them from `crates/libs/mail-form`, which writes the heads and both forms.
- **The log holds a stage and a number**, never the words of the service: those can repeat a key or an address.
- **A report comes as a request** to an address with a secret. `read_callback` proves it before it reads it
  (`crates/contracts/mail-sender/src/proof.rs`). A report can block an address. It never lifts a block and never makes
  a consent. That a mail was opened is no report, and the plugin drops it.

A plugin for `mailbox@1` has the same shape with four operations that only read. `heads` gives a page of new mails, the
oldest first, and the `Place` where the next page goes on; a place the server no longer knows is `cursor_lost`, and
`inbox` begins at a day instead. A head names no subject, so nothing is read of a mail that is not for the project. Two
libraries do the rest for every plugin: `crates/libs/mail-heads` reads the head lines, and says whether the sender is
proven and what is an automatic answer; `crates/libs/reply-text` finds what somebody wrote without the text they
quoted.

The two fakes, `crates/plugins/mail-sender-fake` and `crates/plugins/mailbox-fake`, show the answers without a server. The
suites are `conformance::sender(&bench)` of the one and `conformance::mailbox(&bench)` of the other.

## 12. Not built yet

- The capabilities `events.subscribe`, `events.publish`, `data.read`, `data.write` and `store`: a plugin granted one
  stops the start of the server (section 4).
- A model for a plugin: `model.call` is accepted and opens nothing (section 4). So is `mail.send`, and nothing is planned
  for it, because only the module `delivery` sends mail to people.
- A reference plugin to copy.
- A scaffold for a new plugin crate and a check of the crate it creates.
- `ever-pinler-admin plugins dump` and `plugins env`. The command line has `openapi` only.
- The runner for an operator's JavaScript modules, endpoints on other servers, and the page that shows every
  extension. Until then [extensions.md](extensions.md) describes the old stack.
