#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Starts the program `pinler` from the npm package of the system it runs on, with the same words, and ends as it ends.
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const system = `${process.platform}-${process.arch}`;
const file = process.platform === 'win32' ? 'pinler.exe' : 'pinler';
const name = `@ever-pinler/cli-${system}/bin/${file}`;

let program;
try {
  program = require.resolve(name);
} catch {
  console.error(`pinler: this package has no build for ${system}.`);
  console.error('Install it from the source instead: cargo install --git https://github.com/ever-co/pinler pinler');
  process.exit(2);
}

const ran = spawnSync(program, process.argv.slice(2), { stdio: 'inherit' });
if (ran.error) {
  console.error(`pinler: ${program} could not be started: ${ran.error.message}`);
  process.exit(7);
}
if (ran.signal) process.kill(process.pid, ran.signal);
process.exit(ran.status ?? 1);
