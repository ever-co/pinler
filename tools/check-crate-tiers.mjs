#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Who may depend on whom. The folder of a crate says its tier; an edge goes to the same tier or a lower one.
//   - a module never depends on another module or a plugin, a plugin never on another plugin or a module;
//   - a plugin sees contracts and libraries only, and gets everything else from its host handle;
//   - a client speaks the public API, so it sees the core, contracts and libraries only;
//   - what helps tests stays out of the product: it sits behind a feature `testing`, which only tests turn on;
//   - one crate puts the product together, so one crate names modules and plugins;
//   - only the server has the test controls, behind a feature of the same name that nothing else turns on;
//   - no cycle.
import { foreignLibraries, outsideCalls } from "./lib/pure.mjs";
import { runGuard } from "./lib/guard.mjs";
import { cratesOf, plantedWorkspace } from "./lib/workspace.mjs";

const ID = "[a-z0-9]+(?:-[a-z0-9]+)*";
const TIERS = [
  { label: "core", tier: 0, folder: /^crates\/(core|test-utils)$/, name: (id) => id },
  { label: "contracts", tier: 1, folder: /^crates\/(plugin-api)$/, name: (id) => id },
  {
    label: "contracts",
    tier: 1,
    folder: new RegExp(`^crates/contracts/(${ID})$`),
    name: (id) => `${id.replace(/-api$/, "")}-api`,
  },
  {
    label: "primitives",
    tier: 2,
    folder: /^crates\/(db|http|auth|vault|jobs|events|fetch|metrics|realtime|local-db)$/,
    name: (id) => id,
  },
  { label: "libraries", tier: 2, folder: new RegExp(`^crates/libs/(${ID})$`), name: (id) => id },
  { label: "host", tier: 3, folder: /^crates\/(module-api|plugin-host|life-cycle)$/, name: (id) => id },
  { label: "test controls", tier: 3, folder: /^crates\/(test-controls)$/, name: (id) => id },
  { label: "modules", tier: 4, folder: new RegExp(`^crates/modules/(${ID})$`), name: (id) => `mod-${id}` },
  { label: "plugins", tier: 4, folder: new RegExp(`^crates/plugins/(${ID})$`), name: (id) => `plugin-${id}` },
  { label: "composition", tier: 5, folder: /^crates\/(api|worker|web|mcp|server|admin)$/, name: (id) => id },
  { label: "clients", tier: 5, folder: /^crates\/(pinler)$/, name: (id) => id, bare: true },
  { label: "proof", tier: 6, folder: /^crates\/(integration-tests)$/, name: (id) => id },
];
const TEST_UTILS = "crates/test-utils";
const TEST_FEATURE = "testing";
const TEST_CONTROLS = "crates/test-controls";
const CONTROLS_FEATURE = "test-controls";
const SERVER = "crates/server";
const LOCAL_DATABASE = "crates/local-db";
const COMPOSERS = ["crates/api", "crates/integration-tests"];

function placed(crate) {
  for (const { label, tier, folder, name, bare } of TIERS) {
    const match = folder.exec(crate.path);
    if (!match) continue;
    const wantedName = bare ? name(match[1]) : `ever-pinler-${name(match[1])}`;
    return { ...crate, label, tier, wantedName };
  }
  return null;
}

const isPart = (crate) => crate.tier === 4;
const isPure = (crate) => crate.tier <= 1 || crate.label === "libraries";

/** Whether a crate takes this one only behind one of its features. */
function isOnlyBehind(wanted, crate, { name, optional }) {
  const entries = Object.entries(crate.features);
  const reaching = entries.filter(([, turnsOn]) => turnsOn.some((one) => one === `dep:${name}` || one === name));
  return optional && reaching.every(([feature]) => feature === wanted);
}

/** Why one crate may not depend on another, or nothing. */
function refusal(from, to, edge) {
  const isTest = edge.kind === "dev" || from.label === "proof";
  if (to.path === TEST_UTILS && !isTest && !isOnlyBehind(TEST_FEATURE, from, edge)) return "only tests may use it";
  if (edge.features.includes(TEST_FEATURE) && !isTest) return `only tests may turn on its feature ${TEST_FEATURE}`;
  if (to.path === TEST_CONTROLS && !(from.path === SERVER && isOnlyBehind(CONTROLS_FEATURE, from, edge))) {
    return `only the server has it, behind its feature ${CONTROLS_FEATURE}`;
  }
  if (edge.features.includes(CONTROLS_FEATURE)) {
    return `nothing turns on its feature ${CONTROLS_FEATURE}, a test build asks for it`;
  }
  if (to.path === LOCAL_DATABASE && from.path !== SERVER) {
    return "only the server starts a local database";
  }
  if (isPart(from) && isPart(to)) return "modules and plugins meet through contracts and events, never directly";
  if (from.label === "plugins" && !isPure(to)) return "a plugin gets this from its host handle";
  if (from.label === "libraries" && !isPure(to)) return "a library sees contracts and other libraries only";
  if (from.label === "clients" && !isPure(to)) return "a client speaks the public API, it sees the core, contracts and libraries";
  if (to.tier > from.tier) return `an edge upwards, from ${from.label} to ${to.label}`;
  if (isPart(to) && !COMPOSERS.includes(from.path)) return "only the composition root names modules and plugins";
  return null;
}

function edgeProblems(crates) {
  const byName = new Map(crates.map((crate) => [crate.name, crate]));
  const problems = [];
  for (const crate of crates) {
    for (const edge of crate.dependencies) {
      const { name, kind, own } = edge;
      if (!own) continue;
      const target = byName.get(name);
      if (!target) {
        problems.push(`${crate.name} -> ${name}: not a crate of this workspace`);
        continue;
      }
      const why = refusal(crate, target, edge);
      if (why) problems.push(`${crate.name} -> ${name} (${kind}): ${why}`);
    }
  }
  return problems;
}

/** A feature for the product that turns on what helps tests, here or in another crate. */
function featureProblems(crate) {
  const isForTests = (name) => name === TEST_FEATURE || (crate.path === SERVER && name === CONTROLS_FEATURE);
  const entries = Object.entries(crate.features).filter(([name]) => !isForTests(name));
  const turningOn = (feature) => {
    const leads = (one) => one === feature || one.endsWith(`/${feature}`);
    return entries.filter(([, turnsOn]) => turnsOn.some(leads)).map(([name]) => [name, feature]);
  };
  const leaking = [TEST_FEATURE, CONTROLS_FEATURE].flatMap(turningOn);
  return leaking.map(([name, feature]) => `${crate.name}: its feature ${name} turns on ${feature}`);
}

function cycleProblems(crates) {
  const byName = new Map(crates.map((crate) => [crate.name, crate]));
  const finished = new Set();
  const problems = [];
  const visit = (crate, above) => {
    if (finished.has(crate.name)) return;
    const start = above.indexOf(crate.name);
    if (start !== -1) {
      problems.push(`a cycle: ${[...above.slice(start), crate.name].join(" -> ")}`);
      return;
    }
    for (const { name, kind, own } of crate.dependencies) {
      if (own && kind !== "dev" && byName.has(name)) visit(byName.get(name), [...above, crate.name]);
    }
    finished.add(crate.name);
  };
  for (const crate of crates) visit(crate, []);
  return problems;
}

function check(root) {
  const found = cratesOf(root);
  const crates = found.map(placed).filter(Boolean);
  const known = new Set(crates.map((crate) => crate.path));
  const plugins = crates.filter((crate) => crate.label === "plugins");
  const problems = [
    ...found.filter((crate) => !known.has(crate.path)).map((crate) => `${crate.path}: this folder has no tier`),
    ...crates
      .filter((crate) => crate.name !== crate.wantedName)
      .map((crate) => `${crate.path}: the crate is called ${crate.name}, its folder asks for ${crate.wantedName}`),
    ...edgeProblems(crates),
    ...cycleProblems(crates),
    ...crates.flatMap(featureProblems),
    ...plugins.flatMap(foreignLibraries),
    ...plugins.flatMap((plugin) => outsideCalls(root, plugin)),
  ];
  return { problems, summary: `${crates.length} crates in their tiers` };
}

const core = { name: "ever-pinler-core" };
const pluginApi = { name: "ever-pinler-plugin-api", uses: ["crates/core"] };
const db = { name: "ever-pinler-db", uses: ["crates/core"] };
const plugin = (more) => ({
  "crates/core": core,
  "crates/plugin-api": pluginApi,
  "crates/db": db,
  "crates/plugins/mail-smtp": { name: "ever-pinler-plugin-mail-smtp", uses: ["crates/plugin-api"], ...more },
});
const pluginUsing = (...uses) => plugin({ uses: ["crates/plugin-api", ...uses] });
const testing = { testing: ["dep:ever-pinler-test-utils"] };
const withTestHelpers = (features, more) => ({
  "crates/test-utils": { name: "ever-pinler-test-utils" },
  "crates/db": { ...db, uses: [{ to: "crates/test-utils", optional: true }], features },
  ...more,
});
const withControls = (server, more) => ({
  "crates/test-controls": { name: "ever-pinler-test-controls" },
  "crates/server": {
    name: "ever-pinler-server",
    uses: [{ to: "crates/test-controls", optional: true }],
    features: { "test-controls": ["dep:ever-pinler-test-controls"] },
    ...server,
  },
  ...more,
});
const tree = (name, crates, expect) => ({ name, files: plantedWorkspace(crates), expect });

const planted = [
  tree(
    "a workspace in order",
    {
      ...plugin({
        uses: ["crates/plugin-api", "serde"],
        tests: ["crates/test-utils", "tokio"],
        code: '// std::env::var("A")\nconst A: &str = "std::fs::read";\n#[cfg(test)]\nmod tests { use std::fs; }\n',
      }),
      "crates/test-utils": { name: "ever-pinler-test-utils", uses: ["crates/core"] },
      "crates/contracts/research-api": { name: "ever-pinler-research-api", uses: ["crates/core"] },
      "crates/modules/research": { name: "ever-pinler-mod-research", uses: ["crates/db"] },
      "crates/api": { name: "ever-pinler-api", uses: ["crates/modules/research", "crates/plugins/mail-smtp"] },
    },
    undefined,
  ),
  tree("a folder without a tier", { "crates/misc": { name: "ever-pinler-misc" } }, /has no tier/),
  tree("a name that does not fit", { "crates/core": { name: "ever-pinler-kernel" } }, /asks for ever-pinler-core/),
  tree(
    "an edge upwards",
    { "crates/core": { ...core, uses: ["crates/db"] }, "crates/db": { name: "ever-pinler-db" } },
    /an edge upwards, from core to primitives/,
  ),
  tree(
    "an edge upwards in a test",
    { "crates/core": { ...core, tests: ["crates/db"] }, "crates/db": { name: "ever-pinler-db" } },
    /\(dev\): an edge upwards/,
  ),
  tree(
    "a module that uses another module",
    {
      "crates/modules/alerts": { name: "ever-pinler-mod-alerts", uses: ["crates/modules/research"] },
      "crates/modules/research": { name: "ever-pinler-mod-research" },
    },
    /mod-alerts -> ever-pinler-mod-research .*never directly/,
  ),
  tree(
    "a module that uses a plugin in its tests",
    {
      "crates/modules/alerts": { name: "ever-pinler-mod-alerts", tests: ["crates/plugins/mail-fake"] },
      "crates/plugins/mail-fake": { name: "ever-pinler-plugin-mail-fake" },
    },
    /mod-alerts -> ever-pinler-plugin-mail-fake \(dev\).*never directly/,
  ),
  tree(
    "a kernel crate that names a module",
    {
      "crates/server": { name: "ever-pinler-server", uses: ["crates/modules/alerts"] },
      "crates/modules/alerts": { name: "ever-pinler-mod-alerts" },
    },
    /only the composition root names modules/,
  ),
  tree(
    "a cycle",
    {
      "crates/db": { name: "ever-pinler-db", uses: ["crates/jobs"] },
      "crates/jobs": { name: "ever-pinler-jobs", uses: ["crates/db"] },
    },
    /a cycle: /,
  ),
  tree(
    "test helpers in the product",
    {
      "crates/db": { name: "ever-pinler-db", uses: ["crates/test-utils"] },
      "crates/test-utils": { name: "ever-pinler-test-utils" },
    },
    /only tests may use it/,
  ),
  tree(
    "test helpers behind the feature for tests",
    withTestHelpers(testing, {
      "crates/jobs": { name: "ever-pinler-jobs", tests: [{ to: "crates/db", features: ["testing"] }] },
    }),
    undefined,
  ),
  tree(
    "test helpers behind another feature",
    withTestHelpers({ extra: ["dep:ever-pinler-test-utils"] }),
    /only tests may use it/,
  ),
  tree(
    "the feature for tests in the product",
    withTestHelpers(testing, {
      "crates/jobs": { name: "ever-pinler-jobs", uses: [{ to: "crates/db", features: ["testing"] }] },
    }),
    /only tests may turn on its feature testing/,
  ),
  tree(
    "a feature that turns on the one for tests",
    withTestHelpers({ ...testing, default: ["testing"] }),
    /its feature default turns on testing/,
  ),
  tree("test controls behind their feature", withControls(), undefined),
  tree(
    "test controls in every server",
    withControls({ uses: ["crates/test-controls"], features: {} }),
    /only the server has it, behind its feature test-controls/,
  ),
  tree(
    "test controls that a release would turn on",
    withControls({ features: { default: ["test-controls"], "test-controls": ["dep:ever-pinler-test-controls"] } }),
    /its feature default turns on test-controls/,
  ),
  tree(
    "test controls behind another feature",
    withControls({ features: { full: ["dep:ever-pinler-test-controls"] } }),
    /only the server has it, behind its feature test-controls/,
  ),
  tree(
    "test controls in another program",
    withControls(undefined, { "crates/admin": { name: "ever-pinler-admin", uses: ["crates/test-controls"] } }),
    /admin -> ever-pinler-test-controls .*only the server has it/,
  ),
  tree(
    "another program that turns the test controls on",
    withControls(undefined, {
      "crates/admin": { name: "ever-pinler-admin", uses: [{ to: "crates/server", features: ["test-controls"] }] },
    }),
    /nothing turns on its feature test-controls/,
  ),
  tree(
    "a library with the database",
    {
      "crates/libs/page-text": { name: "ever-pinler-page-text", uses: ["crates/db"] },
      "crates/db": { name: "ever-pinler-db" },
    },
    /a library sees contracts/,
  ),
  ...["vault", "jobs", "fetch"].map((primitive) =>
    tree(
      `a plugin with ${primitive}`,
      {
        ...pluginUsing(`crates/${primitive}`),
        [`crates/${primitive}`]: { name: `ever-pinler-${primitive}` },
      },
      /from its host handle/,
    ),
  ),
  tree("a plugin with the database", pluginUsing("crates/db"), /from its host handle/),
  tree("a client of the API", { "crates/core": core, "crates/pinler": { name: "pinler", uses: ["crates/core"] } }, undefined),
  tree(
    "a client with the database",
    { "crates/core": core, "crates/db": db, "crates/pinler": { name: "pinler", uses: ["crates/db"] } },
    /pinler -> ever-pinler-db .*a client speaks the public API/,
  ),
  tree("a client with the name of the others", { "crates/pinler": { name: "ever-pinler-pinler" } }, /asks for pinler$/m),
  tree("a plugin with its own web client", pluginUsing("reqwest"), /`reqwest` is not on the list/),
  tree("a plugin with its own database library", pluginUsing("sqlx"), /`sqlx` is not on the list/),
  tree(
    "a plugin that reads the environment",
    plugin({ code: 'fn key() -> Option<String> {\n    std::env::var("KEY").ok()\n}\n' }),
    /src\/lib\.rs:2: reads the environment/,
  ),
  tree("a plugin that imports the environment in a group", plugin({ code: "use std::{env, fmt};\n" }), /reads the env/),
  tree("a plugin that opens files", plugin({ code: "use std::fs;\n" }), /opens files/),
  tree("a plugin that starts a program", plugin({ code: "use std::process::Command;\n" }), /starts programs/),
  tree("a plugin that opens a connection", plugin({ code: "use std::net::TcpStream;\n" }), /opens connections/),
];

await runGuard({ name: "crate tiers", check, planted });
