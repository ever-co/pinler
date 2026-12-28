// SPDX-License-Identifier: Apache-2.0
// Everything a change must pass: the build, the types and the tests of the packages, and the Rust checks.
//
//   node scripts/verify.mjs
//
// The Rust checks work in a container of their own, so they run beside the others and their log follows at the end.
// One run shows the result of both, also when the first one fails. The browser tests in that container start only
// once the packages are checked, because a browser that waits for a busy processor fails tests that are right.
import { spawn, spawnSync } from 'node:child_process';
import { closeSync, mkdtempSync, openSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
// The release build of the web app is checked for anything of the tests right after it is made, and a feature made by
// the scaffold has to pass every check of the web app once the tests have run.
const PACKAGES =
  'pnpm build && node tools/check-release-build.mjs && pnpm type-check && pnpm test && node tools/check-dummy-feature.mjs';

/** Starts a script with a channel to it, and a promise of its exit code and its log. */
function startBeside(script) {
  const folder = mkdtempSync(join(tmpdir(), 'pinler-verify-'));
  const file = join(folder, 'log');
  const log = openSync(file, 'w');
  const program = spawn(process.execPath, [script], { cwd: root, stdio: ['ignore', log, log, 'ipc'] });
  closeSync(log);
  const ended = new Promise((done, failed) => {
    program.on('error', failed);
    program.on('exit', (code) => {
      const output = readFileSync(file, 'utf8');
      rmSync(folder, { recursive: true });
      done({ code, output });
    });
  });
  return { program, ended };
}

/** Tells a script started beside the packages that they are checked, by closing the channel to it. */
function tellPackagesChecked(program) {
  if (program.connected) program.disconnect();
}

const rust = startBeside('scripts/verify-rust.mjs');
const packages = spawnSync(PACKAGES, { cwd: root, shell: true, stdio: 'inherit' });
if (packages.status !== 0) console.error(`Failed: ${PACKAGES}. The log of the Rust checks follows.`);
tellPackagesChecked(rust.program);
const { code, output } = await rust.ended;
process.stdout.write(output);
process.exitCode = packages.status === 0 && code === 0 ? 0 : 1;
