// SPDX-License-Identifier: Apache-2.0
import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { copyPlan, readNames, screen } from "./copy-plan.mjs";

// Made-up outside names, so the test names no real one.
const NAMES = readNames("# made up\nExamplecorp\n\nExample Search\n");

const SOUND_PLAN = {
  "architecture.md": "# Architecture\n\nThe tiers are in [the spec](specs/017-foundation/spec.md#tiers).\n",
  "porting-guide.md": "# Porting\n\nRead [the architecture](architecture.md) and [the rules](testing-and-evidence.md).\n",
  "testing-and-evidence.md": "# Testing\n\nTests use `example.com`.\n",
  "specs/017-foundation/spec.md": "# Foundation\n\nSee [the architecture](../../architecture.md) and [020](../020-port/spec.md).\n",
  "specs/020-port/spec.md": "# Port\n\nEvery row has an owner of a workspace who reads it.\n",
  "specs/018-subscribers/spec.md": "# Subscribers\n\nNot being built yet.\n",
  "specs/038-later/spec.md": "# Later\n",
  "research/notes.md": "# Notes\n",
  "owner-decisions.md": "# Decisions\n",
};

function withPlan(files, run) {
  const root = mkdtempSync(join(tmpdir(), "pinler-copy-plan-"));
  try {
    for (const [path, text] of Object.entries(files)) {
      const file = join(root, "plan", path);
      mkdirSync(dirname(file), { recursive: true });
      writeFileSync(file, text);
    }
    return run(join(root, "plan"), join(root, "repository"));
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

const reasonsOf = (text) => screen(text, NAMES).map(({ reason }) => reason);

test("a sound plan is copied whole, and only the files that belong in the repository", () => {
  withPlan(SOUND_PLAN, (plan, repository) => {
    const { copied, refused } = copyPlan(plan, repository, { names: NAMES, write: true });
    assert.deepEqual(refused, []);
    assert.deepEqual(copied.map(({ to }) => to).sort(), [
      "docs/architecture.md",
      "docs/porting-guide.md",
      "docs/testing.md",
      "specs/017-foundation/spec.md",
      "specs/020-port/spec.md",
    ]);
    assert.equal(existsSync(join(repository, "specs/018-subscribers/spec.md")), false);
    assert.equal(existsSync(join(repository, "research/notes.md")), false);
  });
});

test("links between copied files point at their new places", () => {
  withPlan(SOUND_PLAN, (plan, repository) => {
    copyPlan(plan, repository, { names: NAMES, write: true });
    const read = (path) => readFileSync(join(repository, path), "utf8");
    assert.match(read("docs/architecture.md"), /\(\.\.\/specs\/017-foundation\/spec\.md#tiers\)/);
    assert.match(read("docs/porting-guide.md"), /\(architecture\.md\).*\(testing\.md\)/);
    assert.match(read("specs/017-foundation/spec.md"), /\(\.\.\/\.\.\/docs\/architecture\.md\).*\(\.\.\/020-port\/spec\.md\)/);
  });
});

test("a file with one line that must stay out is refused whole, with its line", () => {
  const plan = { ...SOUND_PLAN, "porting-guide.md": "# Porting\n\nThe owner decided this on 2026-12-14.\n" };
  withPlan(plan, (folder, repository) => {
    const { copied, refused } = copyPlan(folder, repository, { names: NAMES, write: true });
    assert.deepEqual(refused, [{ file: "porting-guide.md", line: 3, reason: "mentions a person" }]);
    assert.equal(copied.some(({ from }) => from === "porting-guide.md"), false);
    assert.equal(existsSync(join(repository, "docs/porting-guide.md")), false);
    assert.equal(existsSync(join(repository, "docs/architecture.md")), true);
  });
});

test("a spec with one refused page stays out whole", () => {
  const plan = { ...SOUND_PLAN, "specs/020-port/tasks.md": "# Tasks\n\n- [ ] T1 ask the handover\n" };
  withPlan(plan, (folder, repository) => {
    const { refused, held } = copyPlan(folder, repository, { names: NAMES, write: true });
    assert.deepEqual(refused, [
      { file: "specs/020-port/tasks.md", line: 3, reason: "holds a path of the plan's own folders" },
    ]);
    assert.deepEqual(held.map(({ from }) => from), ["specs/020-port/spec.md"]);
    assert.equal(existsSync(join(repository, "specs/020-port/spec.md")), false);
    assert.equal(existsSync(join(repository, "specs/017-foundation/spec.md")), true);
  });
});

test("a page that is never copied keeps its whole spec out, and says so", () => {
  const plan = { ...SOUND_PLAN, "specs/020-port/handover.md": "# Notes\n\nNothing here.\n" };
  withPlan(plan, (folder, repository) => {
    const { refused, held } = copyPlan(folder, repository, { names: NAMES, write: true });
    assert.deepEqual(refused, [{ file: "specs/020-port/handover.md", reason: "is a page that is never copied" }]);
    assert.deepEqual(held.map(({ from }) => from), ["specs/020-port/spec.md"]);
    assert.equal(existsSync(join(repository, "specs/020-port")), false);
  });
});

test("a page in a folder of a spec is copied with its spec", () => {
  const plan = { ...SOUND_PLAN, "specs/020-port/contracts/rows.md": "# Rows\n" };
  withPlan(plan, (folder, repository) => {
    const { refused } = copyPlan(folder, repository, { names: NAMES, write: true });
    assert.deepEqual(refused, []);
    assert.equal(existsSync(join(repository, "specs/020-port/contracts/rows.md")), true);
  });
});

test("without outside names nothing is copied", () => {
  withPlan(SOUND_PLAN, (plan, repository) => {
    assert.throws(() => copyPlan(plan, repository, {}), /no outside names/);
    assert.throws(() => copyPlan(plan, repository, { names: [] }), /no outside names/);
    assert.equal(existsSync(repository), false);
  });
  assert.throws(() => readNames("# only a comment\n\n"), /holds no name/);
});

test("a check copies nothing", () => {
  withPlan(SOUND_PLAN, (plan, repository) => {
    const { copied } = copyPlan(plan, repository, { names: NAMES });
    assert.equal(copied.length, 5);
    assert.equal(existsSync(repository), false);
  });
});

test("each kind of line is refused for its reason", () => {
  const cases = [
    ["This plan is confidential.", "says it is confidential"],
    ["Owner decision 12", "mentions a person"],
    ["Owner (2026-03-01) said this.", "mentions a person"],
    ["His word on this.", "mentions a person"],
    ["He decides.", "mentions a person"],
    ["His answer follows.", "mentions a person"],
    ["A private repository.", "is about a launch"],
    ["The repository is private.", "is about a launch"],
    ["It becomes public on 2026-03-01.", "is about a launch"],
    ["Nothing public before sign-off.", "is about a launch"],
    ["Never in production.", "is about a launch"],
    ["The EXAMPLE SEARCH record.", "names a product, company or person from outside"],
    ["Ready before the launch.", "is about a launch"],
    ["Then the product goes live.", "is about a launch"],
    ["A plan costs $9 a month.", "is about prices"],
    ["The pricing page lists it.", "is about prices"],
    ["Our customers asked for it.", "is about customers"],
    ["As the owner said (owner, 2026-12-13).", "mentions a person"],
    ["Build in `D:/Work/example/x`.", "holds a path of a computer"],
    ["Start it from /d/work/example.", "holds a path of a computer"],
    ["Facts in [note 09](../research/topic/09.md).", "holds a path of the plan's own folders"],
    ["See `briefs/lanes/X.md`.", "holds a path of the plan's own folders"],
    ["The handover says so.", "holds a path of the plan's own folders"],
    ["The database at 10.0.4.12 answers.", "holds an internal address"],
    ["Reach it at api.pinler.svc inside.", "holds an internal address"],
    ["Built like Examplecorp does it.", "names a product, company or person from outside"],
    ["Ranked by Example Search.", "names a product, company or person from outside"],
  ];
  for (const [line, reason] of cases) assert.deepEqual(reasonsOf(line), [reason], line);
});

test("ordinary lines pass", () => {
  const lines = [
    "An owner of a workspace switches a module on.",
    "Owners and operators may call it.",
    "Tests run against 127.0.0.1 and `example.com`.",
    "The files are in `packages/destinations/data/` and `crates/db/src`.",
    "Examples of a search are made up.",
  ];
  for (const line of lines) assert.deepEqual(reasonsOf(line), [], line);
});
