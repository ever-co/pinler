// SPDX-License-Identifier: Apache-2.0
// The frame of every guard in this folder.
//
//   node tools/check-<name>.mjs [folder]      checks the repository, or the given folder
//   node tools/check-<name>.mjs --self-test   writes small trees with a planted violation; each one has to be refused
//
// A planted tree is `{ name, files, expect }`: file contents by path, and what the refusal has to say. A tree without
// `expect` is in order and has to pass.
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const repository = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..");

function writeTree(folder, files) {
  for (const [path, content] of Object.entries(files)) {
    const file = join(folder, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, content);
  }
}

/** The problems a check finds in a planted tree. */
async function problemsOf(check, files) {
  const folder = mkdtempSync(join(tmpdir(), "pinler-guard-"));
  try {
    writeTree(folder, files);
    const { problems } = await check(folder);
    return problems;
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

function verdict({ expect }, problems) {
  if (!expect) return problems.length === 0;
  return problems.some((problem) => expect.test(problem));
}

async function selfTest(name, check, planted) {
  let failed = 0;
  for (const tree of planted) {
    const problems = await problemsOf(check, tree.files);
    if (verdict(tree, problems)) continue;
    failed += 1;
    const wanted = tree.expect ? `a problem like ${tree.expect}` : "no problem";
    console.error(`${name}: planted "${tree.name}": wanted ${wanted}, got ${JSON.stringify(problems)}`);
  }
  const refused = planted.filter((tree) => tree.expect).length;
  if (refused === 0) {
    failed += 1;
    console.error(`${name}: no violation is planted`);
  }
  if (failed === 0) console.log(`${name}: ${refused} planted violations refused`);
  return failed === 0;
}

/**
 * Runs a guard from the command line. `check(folder)` answers `{ problems, summary }`.
 */
export async function runGuard({ name, check, planted }) {
  const [argument] = process.argv.slice(2);
  if (argument === "--self-test") {
    process.exitCode = (await selfTest(name, check, planted)) ? 0 : 1;
    return;
  }
  const { problems, summary } = await check(argument ? resolve(argument) : repository);
  for (const problem of problems) console.error(`${name}: ${problem}`);
  if (problems.length === 0) console.log(`${name}: ${summary}`);
  process.exitCode = problems.length === 0 ? 0 : 1;
}
