// SPDX-License-Identifier: Apache-2.0
// The programs a test needs: an empty database, and the server as it is built for tests.
import { type ChildProcess, execFile, spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { setTimeout as wait } from 'node:timers/promises';
import { promisify } from 'node:util';

const root = fileURLToPath(new URL('../../../..', import.meta.url));
const ending = process.platform === 'win32' ? '.exe' : '';
const builds = resolve(root, process.env.CARGO_TARGET_DIR ?? 'target', 'debug');
const testDatabases = 'postgres://postgres:postgres@127.0.0.1:55418/postgres';
const patience = 60_000;

/** The folder of the built web app. */
export const webFolder = join(root, 'apps', 'app', 'dist');

function program(name: string, command: string): string {
  const path = join(builds, name + ending);
  if (!existsSync(path)) throw new Error(`${path} is not there. Run: ${command}`);
  return path;
}

async function ended(child: ChildProcess) {
  if (child.exitCode === null && child.signalCode === null) await once(child, 'exit');
}

export interface Database {
  owner: string;
  runtime: string;
  close: () => Promise<void>;
}

/** A database nobody else uses. It goes when `close` is called, and also when this process is killed. */
export async function emptyDatabase(): Promise<Database> {
  const path = program('examples/database', 'cargo build -p ever-pinler-test-utils --example database');
  const env = { PINLER_TEST_DATABASE_URL: testDatabases, ...process.env };
  const child = spawn(path, { env, stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true });
  const complaints: string[] = [];
  child.stderr.on('data', (part: Buffer) => complaints.push(part.toString()));
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  const { value: owner } = await lines.next();
  const { value: runtime } = await lines.next();
  if (!owner || !runtime) throw new Error(`There is no database for this test. ${complaints.join('')}`);
  const close = async () => {
    child.stdin.end();
    await ended(child);
  };
  return { owner, runtime, close };
}

export interface Certificate {
  /** The certificate of the authority that signed it. */
  authority: string;
  certificate: string;
  key: string;
}

/** A new certificate for sites with these names, from an authority nobody knows. */
export async function certificateFor(names: readonly string[]): Promise<Certificate> {
  const path = program('examples/certificate', 'cargo build -p ever-pinler-test-utils --example certificate');
  const { stdout } = await promisify(execFile)(path, [...names], { windowsHide: true });
  return JSON.parse(stdout) as Certificate;
}

export interface Program {
  /** What it has written so far. */
  log: () => string;
  close: () => Promise<void>;
}

const answers = async (address: string) => (await fetch(address).catch(() => null))?.ok ?? false;

/** Starts the server with these settings and nothing of this computer's, and waits until it is ready. */
export async function startProgram(settings: Record<string, string>, ready: string): Promise<Program> {
  const path = program('ever-pinler-server', 'cargo build -p ever-pinler-server --features test-controls');
  if (await answers(ready)) throw new Error(`Another server already answers at ${ready}. Stop it first.`);
  const ofTheSystem = ['PATH', 'SystemRoot', 'TEMP', 'TMP', 'HOME'];
  const kept = ofTheSystem.flatMap((name) => (process.env[name] ? [[name, process.env[name]]] : []));
  const env = { ...Object.fromEntries(kept), ...settings };
  const child = spawn(path, { env, stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true });
  const written: string[] = [];
  for (const stream of [child.stdout, child.stderr]) {
    stream.on('data', (part: Buffer) => written.push(part.toString()));
  }
  const log = () => written.join('');
  const close = async () => {
    child.kill();
    await ended(child);
  };
  const until = Date.now() + patience;
  while (Date.now() < until && child.exitCode === null) {
    if (await answers(ready)) return { log, close };
    await wait(100);
  }
  await close();
  throw new Error(`The server did not start.\n${log()}`);
}
