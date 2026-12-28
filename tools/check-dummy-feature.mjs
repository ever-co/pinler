#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Proves that a feature made by `new-feature.mjs` passes every check of the web app while it changes nothing but its own
// folder and the list of `apps/app`. It makes the feature `dummy` in this checkout, runs the checks, and takes all of it
// back, also when a check fails. It needs the installed packages of the web app, so `guards.mjs` leaves it to the
// justfile.
//
//   node tools/check-dummy-feature.mjs               a new feature passes
//   node tools/check-dummy-feature.mjs --self-test   a planted text outside its catalogue, or a package it cannot borrow, is refused
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, lstatSync, readFileSync, rmSync, symlinkSync, unlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { repository } from "./lib/guard.mjs";
import { scaffold } from "./new-feature.mjs";

const NAME = "dummy";
const FOLDER = `packages/features/${NAME}`;
const LISTS = ["apps/app/src/features.ts", "apps/app/package.json"];
// Instead of an install: the dummy uses the packages of New project, and the app finds the dummy by a link.
const BORROWED = "packages/features/projects";
const LINKS = [
  { link: `${FOLDER}/node_modules`, target: `${BORROWED}/node_modules` },
  { link: `apps/app/node_modules/@ever-pinler/feature-${NAME}`, target: FOLDER },
];
const CHECKS = [
  { name: "boundaries of the web app", folder: ".", program: "tools/check-web-boundaries.mjs", options: [] },
  { name: "licence headers", folder: ".", program: "tools/check-licence-headers.mjs", options: [] },
  { name: "types of the feature", folder: FOLDER, program: "node_modules/typescript/bin/tsc", options: ["--noEmit"] },
  { name: "types of the app", folder: "apps/app", program: "node_modules/typescript/bin/tsc", options: ["--noEmit"] },
  {
    name: "tests of the feature and of the list",
    folder: "apps/app",
    program: "node_modules/vitest/vitest.mjs",
    options: ["run", "--project", "unit", `../../${FOLDER}`, "src/features.test.ts"],
  },
];
const PLANTED = `${FOLDER}/src/page.tsx`;

function changedPaths(root) {
  const output = execFileSync("git", ["status", "--porcelain", "--untracked-files=all"], { cwd: root, encoding: "utf8" });
  return new Set(output.split("\n").filter(Boolean).map((line) => line.slice(3)));
}

const isOwn = (path) => path.startsWith(`${FOLDER}/`) || LISTS.includes(path);

function packagesOf(root, folder) {
  const { dependencies = {}, devDependencies = {} } = JSON.parse(readFileSync(join(root, folder, "package.json"), "utf8"));
  return { ...dependencies, ...devDependencies };
}

/** The packages the dummy asks for that the borrowed folder does not hold in the same version. */
function unborrowed(root) {
  const borrowed = packagesOf(root, BORROWED);
  return Object.entries(packagesOf(root, FOLDER))
    .filter(([name, version]) => borrowed[name] !== version)
    .map(([name, version]) => `${name} ${version}`);
}

function removeLink(path) {
  const found = lstatSync(path, { throwIfNoEntry: false });
  if (found) unlinkSync(path);
}

/** Puts the checkout back as it was: the links first, so removing the folder never follows them. */
function takeBack(root, lists) {
  for (const { link } of LINKS) removeLink(join(root, link));
  rmSync(join(root, FOLDER), { recursive: true, force: true });
  for (const [path, content] of lists) writeFileSync(join(root, path), content);
}

function run(root, { name, folder, program, options }) {
  const result = spawnSync(process.execPath, [program, ...options], { cwd: join(root, folder), encoding: "utf8" });
  const passed = result.status === 0;
  console.log(`dummy feature: ${name}: ${passed ? "passed" : "failed"}`);
  if (!passed) console.error(`${result.stdout}${result.stderr}`.trim().split("\n").slice(-30).join("\n"));
  return passed;
}

/** What an interrupted run left behind. Taking it back from here would keep the lines that name the dummy. */
function leftovers(root, lists) {
  const named = lists.filter(([, content]) => content.includes(`@ever-pinler/feature-${NAME}`)).map(([path]) => path);
  const folder = existsSync(join(root, FOLDER)) ? [FOLDER] : [];
  return [...folder, ...named];
}

/** Makes the dummy, answers whether the given checks pass, and takes everything back. */
function withDummy(root, checks, plant) {
  const before = changedPaths(root);
  const lists = LISTS.map((path) => [path, readFileSync(join(root, path), "utf8")]);
  const left = leftovers(root, lists);
  if (left.length > 0) {
    console.error(`dummy feature: an earlier run left the dummy in ${left.join(", ")}; take it out first`);
    return false;
  }
  try {
    scaffold(root, NAME);
    plant?.(root);
    const strangers = [...changedPaths(root)].filter((path) => !before.has(path) && !isOwn(path));
    if (strangers.length > 0) {
      console.error(`dummy feature: the scaffold changed more than its folder and the list: ${strangers.join(", ")}`);
      return false;
    }
    const missing = unborrowed(root);
    if (missing.length > 0) {
      console.error(`dummy feature: ${BORROWED} does not hold what the dummy asks for: ${missing.join(", ")}`);
      return false;
    }
    for (const { link, target } of LINKS) symlinkSync(join(root, target), join(root, link), "junction");
    return checks.map((check) => run(root, check)).every(Boolean);
  } finally {
    takeBack(root, lists);
  }
}

/** Runs with the list of the app naming the dummy, as an interrupted run leaves it, and puts the list back. */
function withLeftDummy(root) {
  const path = join(root, LISTS[0]);
  const list = readFileSync(path, "utf8");
  writeFileSync(path, `${list}import '@ever-pinler/feature-${NAME}';\n`);
  try {
    return withDummy(root, []);
  } finally {
    writeFileSync(path, list);
  }
}

function plantPackage(root) {
  const path = join(root, FOLDER, "package.json");
  const manifest = JSON.parse(readFileSync(path, "utf8"));
  manifest.devDependencies["planted-package"] = "1.0.0";
  writeFileSync(path, JSON.stringify(manifest));
}

function plantText(root) {
  const page = "export default function Page() {\n  return <p>Planted words</p>;\n}\n";
  writeFileSync(join(root, PLANTED), `// SPDX-License-Identifier: Apache-2.0\n${page}`);
}

if (process.argv[2] === "--self-test") {
  const boundaries = CHECKS.filter(({ name }) => name === "boundaries of the web app");
  const textRefused = !withDummy(repository, boundaries, plantText);
  console.log(`dummy feature: a planted text outside the catalogue is ${textRefused ? "refused" : "not refused"}`);
  const packageRefused = !withDummy(repository, [], plantPackage);
  console.log(`dummy feature: a package it cannot borrow is ${packageRefused ? "refused" : "not refused"}`);
  const leftRefused = !withLeftDummy(repository);
  console.log(`dummy feature: a dummy left by an earlier run is ${leftRefused ? "refused" : "not refused"}`);
  process.exitCode = textRefused && packageRefused && leftRefused ? 0 : 1;
} else {
  process.exitCode = withDummy(repository, CHECKS) ? 0 : 1;
}
