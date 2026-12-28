// SPDX-License-Identifier: Apache-2.0
// Compiles, lints and tests the Rust workspace on Linux, in a container with a Postgres of its own, then opens the web
// app in both browser engines there.
//
//   node scripts/verify-rust.mjs
//
// Without a container `just verify` runs the checks of the Rust workspace, and `test:components` and `test:e2e` of
// `@ever-pinler/app` those of the web app. A computer without Docker is told so and goes on. Where `CI` is set, missing
// Docker is a failure: nobody would notice checks that never ran.
import { execFileSync, spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const DOCKERFILE = 'deploy/docker/rust-tests.Dockerfile';
const GIB = 1024 ** 3;
// A container sees every core of its machine, also where it may use only some of them.
const MOST_JOBS = 8;
const MEMORY_PER_JOB = 1.5 * GIB;
const BEFORE_BROWSER_TESTS = 'before-browser-tests';

/** The cores and the memory of the machine Docker builds on, or null where it cannot build. */
function buildMachine() {
  const info = spawnSync('docker', ['info', '--format', '{{.NCPU}} {{.MemTotal}}'], { encoding: 'utf8' });
  const found = /^(\d+) (\d+)$/.exec(info.stdout?.trim() ?? '');
  const builder = spawnSync('docker', ['buildx', 'version'], { stdio: 'ignore' });
  if (!found || builder.status !== 0) return null;
  return { cores: Number(found[1]), memory: Number(found[2]) };
}

/** How many compilers run at once. */
export function jobsFor({ cores, memory }) {
  const fitting = Math.floor(memory / MEMORY_PER_JOB);
  return Math.max(1, Math.min(cores, fitting, MOST_JOBS));
}

export function rustVersion(toolchainFile) {
  const channel = /^channel = "([^"]+)"$/m.exec(toolchainFile)?.[1];
  if (!channel) throw Error('rust-toolchain.toml names no channel.');
  return channel;
}

function git(...options) {
  return execFileSync('git', options, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
}

function commitOf(name) {
  try {
    return git('rev-parse', '--verify', '--quiet', `${name}^{commit}`);
  } catch {
    return null;
  }
}

/**
 * The commit that stands for `develop`. A checkout made for a check holds no other branch, but there the first parent
 * of the checked commit is the branch it goes into.
 */
function developCommit(checked) {
  const develop = commitOf('origin/develop') ?? commitOf('HEAD^1');
  if (develop) return develop;
  console.info('Rust checks: no earlier commit is here, so a lowered test floor is not seen.');
  return checked;
}

/** A copy of every file Git knows or would take, because other checks write into the working tree meanwhile. */
export function copyOfTheFiles(tree) {
  const options = ['ls-files', '-z', '--cached', '--others', '--exclude-standard'];
  const listed = execFileSync('git', options, { cwd: tree, encoding: 'utf8' }).split('\0');
  const present = listed.filter((path) => path && existsSync(join(tree, path)));
  const copy = mkdtempSync(join(tmpdir(), 'pinler-rust-checks-'));
  for (const path of present) cpSync(join(tree, path), join(copy, path));
  return copy;
}

function buildOptions(machine, files, target) {
  const checked = commitOf('HEAD');
  const values = {
    RUST_VERSION: rustVersion(readFileSync(new URL('../rust-toolchain.toml', import.meta.url), 'utf8')),
    NODE_VERSION: readFileSync(new URL('../.nvmrc', import.meta.url), 'utf8').trim(),
    JOBS: jobsFor(machine),
    CHECKED_COMMIT: checked,
    DEVELOP_COMMIT: developCommit(checked),
    // The cluster has a copy of the packages close by.
    ...(process.env.NPM_CONFIG_REGISTRY && { NPM_CONFIG_REGISTRY: process.env.NPM_CONFIG_REGISTRY }),
  };
  const stage = target ? ['--target', target] : [];
  return [
    'buildx', 'build', '--file', join(files, DOCKERFILE), '--progress', 'plain', '--output', 'type=cacheonly', ...stage,
    '--build-context', `history=${git('rev-parse', '--path-format=absolute', '--git-common-dir')}`,
    ...Object.entries(values).flatMap(([name, value]) => ['--build-arg', `${name}=${value}`]),
    files,
  ];
}

/**
 * Resolves when `scripts/verify.mjs` closes its channel to this script, which it does once the packages are checked, and
 * at once when the channel is closed already or nobody started this script with one.
 */
export function packagesChecked(channel = process) {
  if (!channel.connected) return Promise.resolve();
  return new Promise((done) => {
    channel.once('disconnect', done);
  });
}

/**
 * Builds the image up to the browser tests, waits until the processor is free of the package checks, then builds the
 * rest from the same cache. A failure before the browser tests ends it at once.
 */
export async function buildInOrder({ build, processorFree }) {
  const prepared = build(BEFORE_BROWSER_TESTS);
  if (!prepared) return false;
  await processorFree();
  return build(null);
}

async function verify() {
  // Listening from the start, because the channel usually closes while the image is still being built.
  const packagesDone = packagesChecked();
  const inCI = Boolean(process.env.CI);
  const machine = buildMachine();
  if (!machine) {
    const missing = 'Rust checks: not run, because no Docker with buildx answers here.';
    if (!inCI) {
      console.info(`${missing} Run \`just verify\` instead.`);
      return 0;
    }
    console.error(missing);
    return 1;
  }
  const start = Date.now();
  const files = copyOfTheFiles(root);
  const build = (target) => {
    const run = spawnSync('docker', buildOptions(machine, files, target), { stdio: 'inherit' });
    if (run.error) throw run.error;
    return run.status === 0;
  };
  const processorFree = () => {
    console.info('Rust checks: ready for the browser tests, which wait until the packages are checked.');
    return packagesDone;
  };
  let passed = false;
  try {
    passed = await buildInOrder({ build, processorFree });
  } finally {
    rmSync(files, { recursive: true });
  }
  const minutes = ((Date.now() - start) / 60_000).toFixed(1);
  // The steps after this one need the space, and the next check starts on another machine.
  if (inCI) spawnSync('docker', ['builder', 'prune', '--all', '--force'], { stdio: 'ignore' });
  const report = passed ? console.info : console.error;
  report(`Rust checks: ${passed ? 'passed' : 'failed'} on Linux after ${minutes} minutes.`);
  return passed ? 0 : 1;
}

if (import.meta.main) process.exitCode = await verify();
