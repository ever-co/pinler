// SPDX-License-Identifier: Apache-2.0
// Keeps the copy of the catalog that a build, a self-hosted install and the desktop read with no network.
//
//   node scripts/catalog-update.mjs <checkout of pinler-catalog> [--number 1]   writes a new copy and its lock
//   node scripts/catalog-update.mjs --check                                     proves the copy is the one the lock names
//
// The catalog checks and packs itself with its own tools/bundle.mjs; this script only takes the result over.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { zstdDecompressSync } from 'node:zlib';

export const folder = join(import.meta.dirname, '..', 'catalog');
export const bundleName = 'pinler-catalog.json.zst';
export const lockName = 'lock.json';
const repository = 'ever-co/pinler-catalog';
const largest = 64 * 1024 * 1024;

/** The lock of a packed bundle: where it came from and what it must hold. */
export function lockOf(packed, commit) {
  const bundle = unpack(packed);
  return {
    repository,
    commit,
    version: bundle.version,
    hash: bundle.hash,
    sha256: sha256(packed),
    bytes: packed.length,
    counts: bundle.counts,
    format: bundle.format,
  };
}

/** Everything that does not match between a packed bundle and its lock; empty when the copy is sound. */
export function lockProblems(packed, lock) {
  const problems = [];
  if (packed.length !== lock.bytes) problems.push(`the copy has ${packed.length} bytes, the lock says ${lock.bytes}`);
  if (sha256(packed) !== lock.sha256) problems.push('the copy has another sha256 than the lock');
  let bundle;
  try {
    bundle = unpack(packed);
  } catch (error) {
    return [...problems, `the copy cannot be read: ${error.message}`];
  }
  if (bundle.version !== lock.version) problems.push(`the copy is version ${bundle.version}, the lock says ${lock.version}`);
  if (bundle.hash !== lock.hash) problems.push('the copy names another content hash than the lock');
  if (contentHash(bundle) !== bundle.hash) problems.push('the content of the copy does not give the hash it names');
  if (JSON.stringify(bundle.counts) !== JSON.stringify(lock.counts)) problems.push('the counts of the copy differ from the lock');
  return problems;
}

/** The hash the catalog writes: sha256 over the bundle without version and hash, keys sorted, no spaces. */
export function contentHash(bundle) {
  const { version: _version, hash: _hash, ...content } = bundle;
  return `sha256:${sha256(canonical(content))}`;
}

function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join(',')}]`;
  if (value && typeof value === 'object') {
    const keys = Object.keys(value).filter(key => value[key] !== undefined).sort();
    return `{${keys.map(key => `${JSON.stringify(key)}:${canonical(value[key])}`).join(',')}}`;
  }
  return JSON.stringify(value);
}

function unpack(packed) {
  return JSON.parse(zstdDecompressSync(packed, { maxOutputLength: largest }).toString('utf8'));
}

function sha256(data) {
  return createHash('sha256').update(data).digest('hex');
}

function git(source, ...args) {
  return execFileSync('git', ['-C', source, ...args], { encoding: 'utf8' }).trim();
}

// The released client and its recorded tests still need these IDs in the original order.
export function checkSelection(rows, destinations) {
  if (!Array.isArray(rows) || !rows.length) return ['missing destination selection'];
  const remaining = new Set(destinations.map(entry => entry.id));
  if (remaining.size !== destinations.length) return ['duplicate destination in the catalog'];
  let previous = '';
  for (const { id, path } of rows) {
    if (typeof id !== 'string' || !remaining.delete(id)) return ['missing or repeated destination ' + id];
    if (typeof path !== 'string' || path <= previous) return ['invalid destination order at ' + id];
    previous = path;
  }
  return [];
}

function selectionProblems(packed, target) {
  const file = join(target, 'legacy-destinations.json');
  if (target !== folder && !existsSync(file)) return [];
  return checkSelection(JSON.parse(readFileSync(file, 'utf8')), unpack(packed).destinations);
}

/** Packs the catalog of a clean checkout and puts the copy and its lock beside each other. */
export function update(source, number, target = folder) {
  if (git(source, 'status', '--porcelain') !== '') throw new Error(`${source} has changes that are not committed`);
  const commit = git(source, 'rev-parse', 'HEAD');
  const out = mkdtempSync(join(tmpdir(), 'pinler-catalog-'));
  try {
    execFileSync(process.execPath, [join(source, 'tools', 'bundle.mjs'), source, '--number', String(number), '--out', out], { stdio: 'inherit' });
    const release = JSON.parse(readFileSync(join(out, 'release.json'), 'utf8'));
    const packed = readFileSync(join(out, release.file));
    const lock = lockOf(packed, commit);
    if (lock.version !== release.version) throw new Error('the release file names another version than its bundle');
    const problems = selectionProblems(packed, target);
    if (problems.length) throw new Error(problems.join(', '));
    mkdirSync(target, { recursive: true });
    copyFileSync(join(out, release.file), join(target, bundleName));
    writeFileSync(join(target, lockName), `${JSON.stringify(lock, null, 2)}\n`);
    return lock;
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
}

/** Proves the copy in a folder is the one its lock names. */
export function check(target = folder) {
  const lockFile = join(target, lockName);
  if (!existsSync(lockFile)) return [`${lockFile} is missing`];
  const lock = JSON.parse(readFileSync(lockFile, 'utf8'));
  const packed = readFileSync(join(target, bundleName));
  const problems = lockProblems(packed, lock);
  return problems.length ? problems : selectionProblems(packed, target);
}

function main() {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: { check: { type: 'boolean', default: false }, number: { type: 'string', default: '1' } },
  });
  if (values.check) {
    const problems = check();
    for (const problem of problems) console.error(problem);
    if (problems.length > 0) process.exit(1);
    console.log('The catalog copy is the one the lock names.');
    return;
  }
  if (positionals.length !== 1) {
    console.error('Usage: node scripts/catalog-update.mjs <checkout of pinler-catalog> [--number 1] | --check');
    process.exit(2);
  }
  const lock = update(resolve(positionals[0]), values.number);
  console.log(`catalog ${lock.version} from ${lock.commit.slice(0, 12)}: ${JSON.stringify(lock.counts)}`);
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(import.meta.filename)) main();
