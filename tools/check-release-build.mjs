#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// The release build of the web app holds nothing of the tests: `pages.json` lists no page of the fixture or of the kit,
// and no script carries their addresses or the ids only they have. `scripts/verify.mjs` runs it after the build.
//
//   node tools/check-release-build.mjs [folder]   the folder of the build, `apps/app/dist` by default
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { repository } from "./lib/guard.mjs";

const TEST_PAGES = /^\/(?:fixture|kit)(?:\/|$)/;
const TEST_MARKS = ["/fixture/", "/kit/report", "fixture-switched"];

function scriptsOf(folder) {
  const assets = join(folder, "assets");
  if (!existsSync(assets)) return [];
  return readdirSync(assets).filter((name) => name.endsWith(".js"));
}

/** What of the tests the build at `folder` holds. */
export function releaseProblems(folder) {
  const list = join(folder, "pages.json");
  if (!existsSync(list)) return [`${list} is missing: build the app first`];
  const { pages } = JSON.parse(readFileSync(list, "utf8"));
  const testPages = pages.filter(({ path }) => TEST_PAGES.test(path));
  const problems = testPages.map(({ path }) => `pages.json lists ${path}, a page of the tests`);
  for (const name of scriptsOf(folder)) {
    const code = readFileSync(join(folder, "assets", name), "utf8");
    const marks = TEST_MARKS.filter((mark) => code.includes(mark));
    problems.push(...marks.map((mark) => `assets/${name} carries "${mark}" of the tests`));
  }
  return problems;
}

const isProgram = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isProgram) {
  const folder = process.argv[2] ?? join(repository, "apps/app/dist");
  const problems = releaseProblems(folder);
  for (const problem of problems) console.error(`release build: ${problem}`);
  if (problems.length === 0) console.log(`release build: ${scriptsOf(folder).length} scripts hold nothing of the tests`);
  process.exitCode = problems.length === 0 ? 0 : 1;
}
