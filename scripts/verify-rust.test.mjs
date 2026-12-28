// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { EventEmitter, once } from 'node:events';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { buildInOrder, copyOfTheFiles, jobsFor, packagesChecked, rustVersion } from './verify-rust.mjs';

const script = fileURLToPath(new URL('./verify-rust.mjs', import.meta.url));
const GIB = 1024 ** 3;

/** Runs the script on a computer without any program. */
function runWithoutDocker(settings) {
  const empty = mkdtempSync(join(tmpdir(), 'pinler-no-docker-'));
  try {
    const { Path, PATH, CI, ...rest } = process.env;
    return spawnSync(process.execPath, [script], { encoding: 'utf8', env: { ...rest, PATH: empty, ...settings } });
  } finally {
    rmSync(empty, { recursive: true });
  }
}

test('a computer without Docker goes on and reads what to run instead', () => {
  const run = runWithoutDocker({});
  assert.equal(run.status, 0);
  assert.match(run.stdout, /^Rust checks: not run, .* Run `just verify` instead\.\n$/);
});

test('missing Docker is a failure in CI', () => {
  const run = runWithoutDocker({ CI: 'true' });
  assert.equal(run.status, 1);
  assert.match(run.stderr, /Rust checks: not run/);
});

test('started by verify.mjs without Docker, the script ends once the packages are checked', async () => {
  const empty = mkdtempSync(join(tmpdir(), 'pinler-no-docker-'));
  const { Path, PATH, CI, ...rest } = process.env;
  const program = spawn(process.execPath, [script], { env: { ...rest, PATH: empty }, stdio: ['ignore', 'pipe', 'pipe', 'ipc'] });
  let output = '';
  program.stdout.on('data', (text) => {
    output += text;
  });
  program.disconnect();
  const [code] = await once(program, 'exit');
  rmSync(empty, { recursive: true });
  assert.equal(code, 0);
  assert.match(output, /^Rust checks: not run/);
});

test('the browser tests are built only once the packages are checked', async () => {
  const steps = [];
  let free;
  const processorFree = () => {
    steps.push('waits');
    return new Promise((done) => {
      free = done;
    });
  };
  const build = (target) => {
    steps.push(target ?? 'the rest');
    return true;
  };
  const built = buildInOrder({ build, processorFree });
  await new Promise(setImmediate);
  assert.deepEqual(steps, ['before-browser-tests', 'waits']);
  free();
  assert.equal(await built, true);
  assert.deepEqual(steps, ['before-browser-tests', 'waits', 'the rest']);
});

test('a failure before the browser tests ends the build without waiting', async () => {
  const steps = [];
  const build = (target) => {
    steps.push(target ?? 'the rest');
    return false;
  };
  const processorFree = async () => {
    steps.push('waits');
  };
  assert.equal(await buildInOrder({ build, processorFree }), false);
  assert.deepEqual(steps, ['before-browser-tests']);
});

test('the script waits for the channel to close, and not at all when it is closed or missing', async () => {
  const channel = Object.assign(new EventEmitter(), { connected: true });
  let resolved = false;
  const checked = packagesChecked(channel).then(() => {
    resolved = true;
  });
  await new Promise(setImmediate);
  assert.equal(resolved, false);
  channel.connected = false;
  channel.emit('disconnect');
  await checked;
  assert.equal(resolved, true);
  await packagesChecked({ connected: false });
  await packagesChecked({});
});

test('the number of compilers follows the cores, the memory and the limit of a container', () => {
  assert.equal(jobsFor({ cores: 4, memory: 64 * GIB }), 4);
  assert.equal(jobsFor({ cores: 16, memory: 6 * GIB }), 4);
  assert.equal(jobsFor({ cores: 64, memory: 256 * GIB }), 8);
  assert.equal(jobsFor({ cores: 2, memory: GIB }), 1);
});

test('the Rust version is the one of the toolchain file', () => {
  assert.equal(rustVersion('[toolchain]\nchannel = "1.2.3"\nprofile = "minimal"\n'), '1.2.3');
  assert.throws(() => rustVersion('[toolchain]\n'), /names no channel/);
});

test('the checks see the files of the tree as they are, without the ones Git ignores', () => {
  const tree = mkdtempSync(join(tmpdir(), 'pinler-tree-'));
  const git = (...options) => execFileSync('git', options, { cwd: tree, stdio: 'ignore' });
  const write = (path, text) => writeFileSync(join(tree, path), text);
  git('init');
  mkdirSync(join(tree, 'crates'));
  write('.gitignore', 'built\n');
  write('crates/kept.rs', 'before');
  write('gone.rs', '');
  git('add', '.');
  write('crates/kept.rs', 'after');
  rmSync(join(tree, 'gone.rs'));
  write('new.rs', '');
  write('built', '');

  const copy = copyOfTheFiles(tree);
  assert.equal(readFileSync(join(copy, 'crates/kept.rs'), 'utf8'), 'after');
  assert.ok(existsSync(join(copy, 'new.rs')));
  assert.ok(!existsSync(join(copy, 'gone.rs')));
  assert.ok(!existsSync(join(copy, 'built')));
  rmSync(copy, { recursive: true });
  rmSync(tree, { recursive: true, force: true });
});
