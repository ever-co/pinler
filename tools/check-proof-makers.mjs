#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// What lets a mail go out is made in one place each: a consent, the source of an address, a word of the person, a yes,
// a finished text. The pass a run calls with is made in one place too. Rust has no "only this other crate", so the list
// of who makes each stands here, with the few calls that belong to one module. Whoever needs one asks its owner. It finds
// mistakes and no intent: a crate that takes pains can still go around it.
// A plugin that reads a host of source code has that host in the file of hosts whose addresses are never kept.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { lineAt, rustCodeWithoutTests } from "./lib/code.mjs";
import { filesOf } from "./lib/files.mjs";
import { runGuard } from "./lib/guard.mjs";

const HOSTS = "crates/contracts/people-api/data/hosts-without-addresses.json";

/** The type got another name where it was imported, or in a `type` of its own. */
const otherName = (type) => String.raw`\b${type}\s+as\s+\w|\btype\s+\w+\s*=[^;]*\b${type}\b`;
/** `Type::maker`, also when the type got another name where it was imported, or in a `type` of its own. */
const made = (type, maker) => new RegExp(String.raw`\b${type}\s*>?\s*::\s*${maker}\b|${otherName(type)}`, "g");
/** A type that others have no business with, wherever its name stands. */
const named = (type) => new RegExp(String.raw`\b${type}\b`, "g");
const from = String.raw`\bfrom_(?:value|str|slice|reader)\b`;
/** A type that is read back from JSON, wherever the code beside it names the type. */
const readBack = (type) =>
  new RegExp(
    [
      String.raw`${from}\s*::\s*<[^(;]*\b${type}\b`,
      String.raw`\blet\s+(?:mut\s+)?\w+\s*:[^=;]*\b${type}\b[^=;]*=[^;]*${from}`,
      String.raw`\b${type}\s*>?\s*::\s*deserialize\b`,
    ].join("|"),
    "g",
  );
/** The question a method takes, written down by whoever calls it. */
const asked = (type) => new RegExp(String.raw`\b${type}\s*\{|${otherName(type)}`, "g");
/** A contract that a module or a plugin asks for. */
const usedBy = (contract) =>
  new RegExp(String.raw`\b(?:uses|requires|provider|service|contract)\s*::\s*<\s*dyn\s+(?:\w+\s*::\s*)*${contract}\s*>`, "g");
const called = (method) => new RegExp(String.raw`\.\s*${method}\s*\(`, "g");

const OWNED = [
  {
    what: "ConsentProof::issue",
    pattern: made("ConsentProof", "issue"),
    crates: ["crates/contracts/subscribers-api", "crates/modules/subscribers"],
    instead: "ask `subscribers.consent@1`",
  },
  {
    what: "OutreachProof::issue",
    pattern: made("OutreachProof", "issue"),
    crates: ["crates/contracts/people-api", "crates/modules/people"],
    instead: "ask `people.contacts@1`",
  },
  {
    what: "ReplyProof::issue",
    pattern: made("ReplyProof", "issue"),
    crates: ["crates/contracts/inbox-api", "crates/modules/inbox"],
    instead: "ask `inbox.threads@1`",
  },
  {
    what: "Approval::issue",
    pattern: made("Approval", "issue"),
    crates: ["crates/contracts/approvals", "crates/libs/approval-mark"],
    instead: "call `approval_mark::approve`",
  },
  {
    what: "FinishedMessage::from_parts",
    pattern: made("FinishedMessage", "from_parts"),
    crates: ["crates/contracts/templates-api", "crates/libs/message-render"],
    instead: "ask `templates.render@1`",
  },
  {
    what: "RunPass::issue",
    pattern: made("RunPass", "issue"),
    crates: ["crates/http", "crates/modules/agents"],
    instead: "ask `agents.runs@1`",
  },
  {
    // Whoever holds the parts could change a word and keep the mark. Then a yes would cover what nobody read.
    what: "`MessageParts`",
    pattern: named("MessageParts"),
    crates: ["crates/contracts/templates-api", "crates/libs/message-render"],
    instead: "read a message with `parts()`, and ask `templates.render@1` for one",
  },
  {
    // `delivery` keeps a message in its table until it goes out, with a mark of its own around it.
    what: "a `FinishedMessage` out of JSON",
    pattern: readBack("FinishedMessage"),
    crates: ["crates/contracts/templates-api", "crates/modules/delivery"],
    instead: "ask `templates.render@1`",
  },
  {
    // It takes any words. `delivery` makes it out of a finished message, where it asks whether the yes covers its mark.
    what: "`Outgoing`",
    pattern: asked("Outgoing"),
    crates: ["crates/contracts/mail-sender", "crates/modules/delivery"],
    instead: "hand the message to `delivery.send@1`",
  },
  {
    what: "an `Outgoing` out of JSON",
    pattern: readBack("Outgoing"),
    crates: ["crates/contracts/mail-sender", "crates/modules/delivery"],
    instead: "hand the message to `delivery.send@1`",
  },
  {
    // It takes any words and sends them as the installation, without a yes, a limit or the list "do not write".
    what: "`mail@1`",
    pattern: usedBy("Mail"),
    crates: ["crates/contracts/mail", "crates/modules/identity", "crates/plugins/alert-email"],
    instead: "hand the message to `delivery.send@1`, a test mail too",
  },
  {
    what: "`to-send` of `people.contacts@1`",
    pattern: called("to_send"),
    crates: ["crates/contracts/people-api", "crates/modules/people", "crates/modules/delivery"],
    instead: "hand the message to `delivery.send@1`",
  },
  {
    what: "`signed-up-again` of `delivery.suppression@1`",
    pattern: asked("SignedUpAgain"),
    crates: ["crates/contracts/delivery-api", "crates/modules/delivery", "crates/modules/subscribers"],
    instead: "let `subscribers` say that somebody confirmed",
  },
  {
    what: "`find` of `delivery.send@1`",
    pattern: asked("FindMessages"),
    crates: ["crates/contracts/delivery-api", "crates/modules/delivery", "crates/modules/inbox"],
    instead: "read the conversation from `inbox.threads@1`",
  },
  {
    what: "`note-report` of `delivery.send@1`",
    pattern: asked("NoteReport"),
    crates: ["crates/contracts/delivery-api", "crates/modules/delivery", "crates/modules/inbox"],
    instead: "hand the mail to `inbox.threads@1`",
  },
  {
    what: "`take-in` of `inbox.threads@1`",
    pattern: asked("TakeIn"),
    crates: ["crates/contracts/inbox-api", "crates/modules/inbox", "crates/modules/delivery"],
    instead: "let `delivery` or `inbox` hand in what a mail service brings",
  },
  {
    what: "what every module holds about a person",
    pattern: called("person_data"),
    crates: ["crates/modules/people"],
    instead: "say in your own data plan what you hold, and let `people` ask",
  },
  {
    what: "`known-by` of `people.contacts@1`",
    // `delivery` keeps the list "do not write", `inbox` whom nobody may answer, `subscribers` who left an audience. All hold under every id of a person.
    pattern: asked("AskKnownBy"),
    crates: ["crates/contracts/people-api", "crates/modules/people", "crates/modules/delivery", "crates/modules/inbox", "crates/modules/subscribers"],
    instead: "ask `delivery.suppression@1` who may be written to",
  },
];

/**
 * Libraries that not every crate may use, with the few that do. The preview of `message-render` answers words without a
 * mark. A test may use each of them.
 */
const LIBRARIES = {
  "ever-pinler-message-render": { crates: ["crates/modules/templates"], instead: "ask `templates.render@1`" },
};

/** The host each plugin of `source.control@1` reads. A plugin that reads none, such as the fake, says `null`. */
const SOURCES = {
  "crates/plugins/source-fake": null,
  "crates/plugins/source-github": "github.com",
};
const FILLS_SOURCE = /\bimpl\s+(?:\w+\s*::\s*)*SourceControl\s+for\b/;

const crateOf = (path) => path.split("/").slice(0, 3).join("/");
/** Code that ships. A test may make up a proof, and so may a fake, which no release holds. */
const ships = (path) => /^crates\/.*\/src\/.*\.rs$/.test(path) && !path.includes("/src/testing/");

function callsOfOthers(path, code) {
  const others = OWNED.filter(({ crates }) => !crates.includes(crateOf(path)));
  return others.flatMap(({ what, pattern, crates, instead }) => {
    const found = [...code.matchAll(pattern)].filter((match) => !isType(code, match));
    const owners = crates.join(", ");
    return found.map((match) => `${path}:${lineAt(code, match.index)}: ${what} belongs to ${owners}. Instead, ${instead}`);
  });
}

/** `struct TakeIn {` and `impl X for TakeIn {` are no question to anybody, and `let Outgoing {` takes one apart. */
const isType = (code, match) => /\b(?:struct|impl|for|let)\s+$/.test(code.slice(0, match.index));

/** What a `Cargo.toml` asks for outside its tests, one line each. A table such as `[dependencies.name]` is a line too. */
function askedFor(text) {
  let isTest = false;
  return text.split(/\r?\n/).filter((line) => {
    if (line.startsWith("[")) isTest = line.includes("dev-dependencies");
    return !isTest && !line.trimStart().startsWith("#");
  });
}

function usersOf(path, text) {
  const crate = crateOf(path);
  const lines = askedFor(text);
  return Object.entries(LIBRARIES).flatMap(([library, { crates, instead }]) => {
    const isAsked = lines.some((line) => line.includes(library) && !line.startsWith("name"));
    if (!isAsked || crates.includes(crate)) return [];
    return [`${path}: ${library} is for ${crates.join(", ")}. Instead, ${instead}`];
  });
}

/** In the workspace a library has its own name, so that no crate can ask for it under another one. */
function renamed(text) {
  return Object.keys(LIBRARIES).flatMap((library) => {
    const folder = `/${library.replace("ever-pinler-", "")}"`;
    const lines = askedFor(text).filter((line) => line.includes("=") && (line.includes(folder) || line.includes(library)));
    const others = lines.filter((line) => !line.startsWith(`${library} `));
    return others.map((line) => `Cargo.toml: ${library} has another name here: ${line.trim()}`);
  });
}

function hostsOf(root) {
  const file = join(root, HOSTS);
  if (!existsSync(file)) return [];
  return JSON.parse(readFileSync(file, "utf8")).hosts.map(({ host }) => host);
}

function sourceProblem(plugin, hosts) {
  if (!(plugin in SOURCES)) {
    return `${plugin} reads a host of source code. Add its host to SOURCES in tools/check-proof-makers.mjs and to ${HOSTS}`;
  }
  const host = SOURCES[plugin];
  if (host === null || hosts.includes(host)) return undefined;
  return `${plugin} reads ${host}, and ${HOSTS} does not name it. Add it with the page of its rules`;
}

function check(root) {
  const all = filesOf(root);
  const files = all.filter(ships);
  const sources = new Set();
  const problems = files.flatMap((path) => {
    const code = rustCodeWithoutTests(readFileSync(join(root, path), "utf8"));
    if (path.startsWith("crates/plugins/") && FILLS_SOURCE.test(code)) sources.add(crateOf(path));
    return callsOfOthers(path, code);
  });
  const read = (path) => readFileSync(join(root, path), "utf8");
  const manifests = all.filter((path) => /^crates\/.*\/Cargo\.toml$/.test(path));
  problems.push(...manifests.flatMap((path) => usersOf(path, read(path))));
  if (all.includes("Cargo.toml")) problems.push(...renamed(read("Cargo.toml")));
  const hosts = hostsOf(root);
  problems.push(...[...sources].map((plugin) => sourceProblem(plugin, hosts)).filter(Boolean));
  return { problems, summary: `${OWNED.length} things have one owner, ${sources.size} source plugins name their host` };
}

const emails = (code) => ({ "crates/modules/emails/src/lib.rs": code });
const refused = (name, line, expect) => ({ name, files: emails(`fn a() {\n    ${line}\n}\n`), expect });
const source = (plugin, ...hosts) => ({
  [`crates/plugins/${plugin}/src/lib.rs`]: "impl SourceControl for Host {}\n",
  [HOSTS]: JSON.stringify({ hosts: hosts.map((host) => ({ host })) }),
});
const uses = (crate, lines) => ({ [`${crate}/Cargo.toml`]: `[package]\nname = "x"\n\n${lines}\n` });
const library = "ever-pinler-message-render";
const planted = [
  {
    name: "each by its owner, a test and a fake",
    files: {
      "crates/modules/subscribers/src/lib.rs": "fn a() { ConsentProof::issue(b, c); list.signed_up_again(&call, &txn, SignedUpAgain { d }); people.known_by(&call, AskKnownBy { project, who }); }\n",
      "crates/modules/delivery/src/lib.rs": "fn a() { people.to_send(&call, asked); people.known_by(&call, AskKnownBy { project, who }); }\n",
      "crates/contracts/delivery-api/src/testing/letters.rs": "fn a() { ReplyProof::issue(b); }\n",
      "crates/modules/inbox/src/persons.rs": "fn a() { people.known_by_here(&call, &txn, AskKnownBy { project, who }); }\n",
      "crates/modules/emails/tests/sending.rs": "fn a() { ConsentProof::issue(b, c); }\n",
      "crates/modules/delivery/src/send.rs": "fn a() { Outgoing { key }; from_value::<FinishedMessage>(b); }\n",
      "crates/plugins/mail-post/src/lib.rs": "fn a(mail: Outgoing) { let Outgoing { key, .. } = mail; }\n",
      "crates/plugins/mail-smtp/src/lib.rs": "fn a() { manifest.provides::<dyn Mail>(); registrar.provide::<dyn Mail>(b); }\n",
      "crates/modules/identity/src/mails.rs": "fn a() { cx.provider::<dyn Mail>(); }\n",
      "crates/contracts/delivery-api/src/testing/parts.rs": "fn a() { MessageParts { mark }; }\n",
      ...uses("crates/modules/templates", `[dependencies]\n${library}.workspace = true`),
      ...uses("crates/modules/post", `# ${library}\n[dev-dependencies]\n${library}.workspace = true`),
      "Cargo.toml": `[workspace.dependencies]\n${library} = { path = "crates/libs/message-render" }\n`,
      ...emails("// ConsentProof::issue\nfn a(proof: ConsentProof) {}\n#[cfg(test)]\nmod tests { fn a() { Approval::issue(b); } }\n"),
    },
  },
  refused("a consent", "ConsentProof::issue(project, &membership);", /lib\.rs:2: ConsentProof::issue belongs to .*subscribers\.consent@1/),
  refused("a consent by another name", "use subscribers_api::{ConsentProof as Yes};", /ConsentProof::issue belongs to/),
  refused("a source", "OutreachProof::issue(project, &contact);", /OutreachProof::issue belongs to/),
  refused("a word of the person", "ReplyProof :: issue(&conversation, None);", /ReplyProof::issue belongs to/),
  refused("a yes", "Approval::issue(covers, mark, approver, now);", /approval_mark::approve/),
  refused("the pass of a run", "let pass = RunPass::issue(step);", /`agents\.runs@1`/),
  refused("a finished text", "let made = parts.map(FinishedMessage::from_parts);", /templates\.render@1/),
  refused("a finished text by another name", "type Made = templates_api::FinishedMessage;", /templates\.render@1/),
  refused("a finished text in brackets", "<FinishedMessage>::from_parts(parts);", /templates\.render@1/),
  refused("the parts of a finished text", "let parts: MessageParts = message.parts().clone();", /`MessageParts` belongs to/),
  refused("a finished text out of JSON", "serde_json::from_value::<Vec<FinishedMessage>>(json);", /a `FinishedMessage` out of JSON belongs to/),
  refused("a finished text read into a name", "let message: FinishedMessage = serde_json::from_value(changed)?;", /out of JSON belongs to/),
  refused("a finished text that reads itself", "let read = FinishedMessage::deserialize(changed)?;", /out of JSON belongs to/),
  refused("a mail to a service by another name", "use mail_sender_api::Outgoing as Post;", /`Outgoing` belongs to/),
  refused("a mail to a service by a type", "type Post = mail_sender_api::Outgoing;", /`Outgoing` belongs to/),
  refused("a mail to a service out of JSON", "serde_json::from_str::<Outgoing>(&text);", /an `Outgoing` out of JSON belongs to/),
  {
    name: "a preview that goes out as a mail of the installation",
    files: { "crates/modules/templates/src/lib.rs": "fn a() { cx.provider::<dyn ever_pinler_mail::Mail>(); }\n" },
    expect: /`mail@1` belongs to .*delivery\.send@1/,
  },
  refused("the mail of the installation in a manifest", ".uses::<dyn Mail>()", /`mail@1` belongs to/),
  refused("a mail to a service", "sender.send(&call, Outgoing { key, subject, text });", /`Outgoing` belongs to .*delivery\.send@1/),
  { name: "the library of mails", files: uses("crates/modules/emails", `[dependencies]\n${library}.workspace = true`), expect: /emails\/Cargo\.toml: ever-pinler-message-render is for crates\/modules\/templates/ },
  { name: "the library of mails as a table", files: uses("crates/modules/emails", `[dependencies.${library}]\nworkspace = true`), expect: /is for crates\/modules\/templates/ },
  { name: "the library of mails by another name", files: uses("crates/modules/emails", `[dependencies]\nmails = { package = "${library}", path = "../../libs/message-render" }`), expect: /is for crates\/modules\/templates/ },
  { name: "another name in the workspace", files: { "Cargo.toml": `[workspace.dependencies]\nmails = { path = "crates/libs/message-render", package = "${library}" }\n` }, expect: /Cargo\.toml: ever-pinler-message-render has another name here: mails/ },
  refused("the address of a person", "people\n        .to_send(&call, asked);", /`to-send` of `people\.contacts@1` belongs to/),
  refused("a new consent on the list", "list.signed_up_again(&call, &txn, SignedUpAgain { project });", /`signed-up-again`/),
  refused("a mail by its number", "send.find(&call, FindMessages { mails });", /`find` of `delivery\.send@1`/),
  refused("a report", "send.note_report(&call, &txn, NoteReport { number });", /`note-report`/),
  refused("the names of a person", "people.known_by(&call, AskKnownBy { project, who });", /`known-by` of `people\.contacts@1` belongs to .*delivery\.suppression@1/),
  refused("a mail that came in", "threads.take_in(&call, TakeIn { mail });", /`take-in` of `inbox\.threads@1`/),
  refused("what others hold about a person", "cx.person_data().export(&scope, &person, sink);", /what every module holds about a person belongs to crates\/modules\/people/),
  { name: "source plugins that name their host", files: { ...source("source-github", "github.com"), ...source("source-fake", "github.com") } },
  { name: "a source plugin nobody listed", files: source("source-forge", "github.com"), expect: /source-forge reads a host of source code\. Add its host/ },
  { name: "a source plugin whose host may be kept", files: source("source-github", "sr.ht"), expect: /source-github reads github\.com, and .* does not name it/ },
];

await runGuard({ name: "proof makers", check, planted });
