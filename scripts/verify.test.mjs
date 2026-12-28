// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('./verify.mjs', import.meta.url));

/** Runs the script where the package commands only say what they were asked to do and no Docker answers. */
function runWithStandInPnpm() {
  const folder = mkdtempSync(join(tmpdir(), 'pinler-verify-'));
  try {
    // The package command also runs the release and feature checks with node. The Rust script still uses process.execPath.
    for (const command of ['pnpm', 'node']) {
      const standIn = join(folder, command);
      writeFileSync(standIn, `#!/bin/sh\necho "stand-in ${command} $1"\n`);
      chmodSync(standIn, 0o755);
      writeFileSync(join(folder, `${command}.cmd`), `@echo stand-in ${command} %1\r\n`);
    }
    const { Path, PATH, CI, ...rest } = process.env;
    return spawnSync(process.execPath, [script], { encoding: 'utf8', env: { ...rest, PATH: folder }, timeout: 120_000 });
  } finally {
    rmSync(folder, { recursive: true });
  }
}

test('the Rust checks hear that the packages are checked, and the run ends with both results', () => {
  const run = runWithStandInPnpm();
  assert.equal(run.signal, null, 'the Rust checks still waited for the packages');
  assert.equal(run.status, 0, run.stderr);
  assert.deepEqual(run.stdout.split(/\r?\n/).slice(0, 5), [
    'stand-in pnpm build',
    'stand-in node tools/check-release-build.mjs',
    'stand-in pnpm type-check',
    'stand-in pnpm test',
    'stand-in node tools/check-dummy-feature.mjs',
  ]);
  assert.match(run.stdout, /check-dummy-feature\.mjs\r?\nRust checks: not run/);
});
