// SPDX-License-Identifier: Apache-2.0
// For a check whose planted violations are cases of a test file: `--self-test` runs that file.
import { spawnSync } from 'node:child_process';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// `moduleUrl` is the check's own address. Says whether it was started as a command, and runs its tests when asked to.
export function startedAs(moduleUrl, name) {
  const file = fileURLToPath(moduleUrl);
  const [, started, argument] = process.argv;
  const isCommand = Boolean(started) && resolve(started) === file;
  if (!isCommand || argument !== '--self-test') return { isCommand, isSelfTest: false };
  const { status, stdout, stderr } = spawnSync(process.execPath, ['--test', file.replace(/\.mjs$/, '.test.mjs')], { encoding: 'utf8' });
  const passed = /^\S* ?pass (\d+)$/m.exec(stdout)?.[1];
  console.info(status === 0 ? name + ': ' + passed + ' cases with planted violations pass' : stdout + stderr);
  process.exitCode = status === 0 ? 0 : 1;
  return { isCommand, isSelfTest: true };
}
