#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// A mail to a person leaves through the module `delivery` and nowhere else, because only it asks whether that person may
// be written to. This guard looks for every other way:
//   - the contract of the mail services, and the library that talks to a mail server, outside of the parts named here;
//   - the mail of the installation itself (sign-in, invitation, alert) in a part that is not on its list;
//   - a library for SMTP;
//   - a host of a mail service, in a file or as a tool of the catalog;
//   - connections that are no HTTP.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { zstdCompressSync, zstdDecompressSync } from "node:zlib";
import { lineAt, rustCodeWithoutTests } from "./lib/code.mjs";
import { filesOf } from "./lib/files.mjs";
import { repository, runGuard } from "./lib/guard.mjs";
import { cratesOf, plantedWorkspace } from "./lib/workspace.mjs";

const HOSTS = "tools/mail-service-hosts.json";
const CATALOG = "catalog/pinler-catalog.json.zst";
const WAY = "Only `delivery` sends mail to a person. Queue the message with `delivery.send@1`.";

/** Mails to people: the contract, the module, the services, and what they share. */
const SENDERS = /^crates\/(contracts\/mail-sender|modules\/delivery|libs\/mail-service|plugins\/(mail-sender-[a-z-]+|mail-google|mail-microsoft))$/;
/** Mails of the installation: a code to sign in, an invitation, a new password, an alert. */
const OWN_MAIL = /^crates\/(contracts\/mail|modules\/identity|plugins\/(alert-email|mail-smtp|mail-fake))$/;
const SMTP = /^crates\/(plugins\/mail-smtp|libs\/mail-form)$/;
const TALK = /^crates\/(libs\/smtp-talk|plugins\/mail-sender-smtp)$/;
/** What gives plugins their connections, and the plugins that read and send mail over them. */
const CONNECTIONS = /^crates\/(core|fetch|plugin-api|plugin-host|contracts\/mail-sender|plugins\/(mail-sender-smtp|mail-smtp|mailbox-imap))$/;
/** The tests that start the host or the whole program. */
const PROOF = /^crates\/(plugin-host|integration-tests)$/;

const DEPENDENCIES = [
  { name: "ever-pinler-mail-sender-api", allowed: SENDERS },
  { name: "ever-pinler-smtp-talk", allowed: TALK },
  ...["lettre", "mail-send", "async-smtp", "samotop"].map((name) => ({ name, allowed: SMTP })),
];

const CODE = [
  { what: "asks for a mail service", pattern: /\bdyn\s+(?:\w+::)*MailSender\b/g, allowed: SENDERS },
  { what: "asks for the mail of the installation", pattern: /\bdyn\s+(?:\w+::)*Mail\b/g, allowed: OWN_MAIL },
  { what: "asks for connections of its own", pattern: /\bCapability::Tcp\b/g, allowed: CONNECTIONS },
];

/**
 * Tools of the catalog that send mail until `delivery` answers their job (T2747 of spec 046). A person says yes to each
 * exact mail. A third one is refused.
 */
const TOOLS_FOR_NOW = new Set(["postmark.email-send", "resend.email-send"]);
const JOB = "send.email";

const TEST = /^crates\/(?:.*\/)?(?:tests|examples|benches|testing)\//;
/** What the new app and its server are made of. The old app sends no mail of a workspace. */
const PRODUCT = /^(crates|contracts|packages\/(contract|features|kit|runtime|shell)|apps\/app)\/.*\.(rs|toml|json|ya?ml|tsx?|mjs)$/;

const crateOf = (path) => path.match(/^crates\/(?:(?:contracts|libs|modules|plugins)\/)?[^/]+/)?.[0];

function dependencyProblems(crate) {
  return crate.dependencies.flatMap(({ name, kind }) => {
    const rule = DEPENDENCIES.find((one) => one.name === name);
    const isProof = kind === "dev" && PROOF.test(crate.path);
    if (!rule || rule.allowed.test(crate.path) || isProof) return [];
    return [`${crate.path}: depends on \`${name}\``];
  });
}

function codeProblems(root, path) {
  const code = rustCodeWithoutTests(readFileSync(join(root, path), "utf8"));
  const rules = CODE.filter(({ allowed }) => !allowed.test(crateOf(path)));
  return rules.flatMap(({ what, pattern }) =>
    [...code.matchAll(pattern)].map(({ index }) => `${path}:${lineAt(code, index)}: ${what}`),
  );
}

/** The services with a pattern for their hosts. A `*` stands for one part of a name, or for a gap that code fills in. */
function servicesOf(root) {
  const file = [root, repository].map((folder) => join(folder, HOSTS)).find(existsSync);
  const { services } = JSON.parse(readFileSync(file, "utf8"));
  const part = String.raw`(?:[a-z0-9-]+|\{[^{}]*\}|\$\{[^{}]*\})`;
  return Object.entries(services).map(([name, { plugin, hosts }]) => {
    const written = hosts.map((host) => host.replaceAll(".", String.raw`\.`).replace("*", part));
    return { name, plugin, pattern: new RegExp(`(?<![a-z0-9.-])(?:${written.join("|")})(?![a-z0-9-])`, "gi") };
  });
}

/** What stands in a file, without the unit tests at the end of Rust code. */
function textOf(root, path) {
  const text = readFileSync(join(root, path), "utf8");
  if (!path.endsWith(".rs")) return text;
  return text.slice(0, rustCodeWithoutTests(text).length);
}

function hostProblems(root, path, services) {
  const text = textOf(root, path);
  const others = services.filter(({ plugin }) => !path.startsWith(`${plugin}/`));
  return others.flatMap(({ name, pattern }) =>
    [...text.matchAll(pattern)].map(({ index }) => `${path}:${lineAt(text, index)}: names a host of ${name}`),
  );
}

/** Reading at a mail service is free. A tool that writes there, or answers the job for mails, is on the list or refused. */
function catalogProblems(root, services) {
  const file = join(root, CATALOG);
  if (!existsSync(file)) return [];
  const { providers, tools } = JSON.parse(zstdDecompressSync(readFileSync(file)).toString("utf8"));
  const origins = new Map(providers.map(({ id, origin }) => [id, origin ?? ""]));
  const isAtService = (tool) => {
    const origin = origins.get(tool.id.split(".")[0]) ?? "";
    return services.some(({ pattern }) => origin.search(pattern) !== -1);
  };
  const sending = tools.filter((tool) => tool.does === JOB || (tool.effect !== "read" && isAtService(tool)));
  const ids = new Set(sending.map(({ id }) => id));
  return [
    ...[...ids].filter((id) => !TOOLS_FOR_NOW.has(id)).map((id) => `${CATALOG}: the tool ${id} sends mail by itself`),
    ...[...TOOLS_FOR_NOW]
      .filter((id) => !ids.has(id))
      .map((id) => `${CATALOG}: the tool ${id} sends no mail any more, so it leaves the list of this guard`),
  ];
}

function check(root) {
  const services = servicesOf(root);
  const files = filesOf(root).filter((path) => PRODUCT.test(path) && !TEST.test(path));
  const sources = files.filter((path) => path.endsWith(".rs"));
  const problems = [
    ...cratesOf(root).flatMap(dependencyProblems),
    ...sources.flatMap((path) => codeProblems(root, path)),
    ...files.flatMap((path) => hostProblems(root, path, services)),
    ...catalogProblems(root, services),
  ];
  return {
    problems: problems.map((problem) => `${problem}. ${WAY}`),
    summary: `${files.length} files and ${services.length} services with one way for a mail to a person`,
  };
}

const SENDER_API = { name: "ever-pinler-mail-sender-api" };
const tree = (name, crates, expect, more = {}) => ({ name, files: { ...plantedWorkspace(crates), ...more }, expect });
const one = (path, code, more = {}) => ({ [path]: { name: "ever-pinler-planted", code, ...more } });
const refused = (problem) => new RegExp(`${problem}.*Only .delivery. sends mail to a person`);

const provider = (id, origin) => ({ id, origin });
const tool = (id, effect, does = "read.something") => ({ id, effect, does });
const known = [...TOOLS_FOR_NOW].map((id) => tool(id, "write", JOB));
const catalog = (...tools) => ({
  [CATALOG]: zstdCompressSync(
    Buffer.from(
      JSON.stringify({
        providers: [provider("resend", "https://api.resend.com"), provider("notes", "https://api.notes.test")],
        tools,
      }),
    ),
  ),
});

const planted = [
  tree("the ways a mail may go", {
    "crates/contracts/mail-sender": { ...SENDER_API, code: "fn a(_: &dyn MailSender) {}\n" },
    "crates/modules/delivery": { name: "ever-pinler-mod-delivery", uses: ["crates/contracts/mail-sender"] },
    "crates/plugins/mail-sender-resend": {
      name: "ever-pinler-plugin-mail-sender-resend",
      uses: ["crates/contracts/mail-sender"],
      code: 'const HOST: &str = "api.resend.com";\n',
    },
    "crates/plugin-host": { name: "ever-pinler-plugin-host", tests: ["crates/contracts/mail-sender"] },
    "crates/modules/identity": { name: "ever-pinler-mod-identity", code: "fn a(_: &dyn Mail) {}\n" },
  }),
  tree("other mail and other hosts", one("crates/modules/notes", 'fn a(_: &dyn Mailbox) { b("resend.com"); }\n')),
  tree(
    "a test that has a double",
    one("crates/modules/notes", '#[cfg(test)]\nmod tests { fn a(_: &dyn Mail) { b("api.resend.com"); } }\n'),
  ),
  tree("the tools of today", one("crates/core", ""), undefined, catalog(...known, tool("resend.domains-read", "read"))),
  tree(
    "the contract in another module",
    {
      "crates/contracts/mail-sender": SENDER_API,
      "crates/modules/notes": { name: "ever-pinler-mod-notes", uses: ["crates/contracts/mail-sender"] },
    },
    refused("crates/modules/notes: depends on `ever-pinler-mail-sender-api`"),
  ),
  tree(
    "the contract by its trait",
    one("crates/modules/notes", "fn a() {\n    cx.connected::<dyn mail::MailSender>();\n}\n"),
    refused("src/lib.rs:2: asks for a mail service"),
  ),
  tree(
    "the mail of the installation",
    one("crates/modules/notes", "fn a(_: Arc<dyn Mail>) {}\n"),
    refused("asks for the mail of the installation"),
  ),
  tree(
    "a library for SMTP",
    one("crates/plugins/notes", "", { uses: ["lettre"] }),
    refused("crates/plugins/notes: depends on `lettre`"),
  ),
  tree(
    "a host in code",
    one("crates/plugins/notes", 'const HOST: &str = "https://api.postmarkapp.com/email";\n'),
    refused("src/lib.rs:1: names a host of postmark"),
  ),
  tree(
    "a host with a gap",
    one("crates/plugins/notes", 'fn a() { format!("email.{region}.amazonaws.com"); }\n'),
    refused("names a host of ses"),
  ),
  tree(
    "a host in a file",
    one("crates/plugins/notes", ""),
    refused("services.yaml:2: names a host of mailgun"),
    { "crates/plugins/notes/services.yaml": "services:\n  - https://api.eu.mailgun.net/v3\n" },
  ),
  tree(
    "a connection",
    one("crates/plugins/notes", "fn a() { manifest.capability(Capability::Tcp(rules)); }\n"),
    refused("asks for connections of its own"),
  ),
  tree(
    "a third tool that sends",
    one("crates/core", ""),
    refused("the tool notes.email-send sends mail by itself"),
    catalog(...known, tool("notes.email-send", "write", JOB)),
  ),
  tree(
    "a tool that writes to a mail service",
    one("crates/core", ""),
    refused("the tool resend.batch-send sends mail by itself"),
    catalog(...known, tool("resend.batch-send", "write")),
  ),
  tree(
    "a tool that goes another way now",
    one("crates/core", ""),
    refused("the tool postmark.email-send sends no mail any more"),
    catalog(tool("resend.email-send", "write", JOB)),
  ),
];

await runGuard({ name: "one way out", check, planted });
