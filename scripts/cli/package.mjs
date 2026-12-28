// SPDX-License-Identifier: Apache-2.0
// Builds the program `pinler` for one system and packs it: the archive with its notices, the checksums, and the npm
// package of that system. It publishes nothing; what it writes stays in the output folder.
//
//   node scripts/cli/package.mjs [--target <rust target>] [--no-build] [--out dist/cli] [--publishable]
//
// Without --target it builds for this computer. Each system builds on its own: Linux on Linux, macOS on macOS, Windows
// on Windows. The npm packages are marked private unless --publishable is given.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative } from 'node:path';
import { parseArgs } from 'node:util';

import { tarGz, zip } from './archive.mjs';
import { archiveOf, buildOf, npmPackageOf, programOf, workspaceOf } from './targets.mjs';

const ROOT = join(import.meta.dirname, '..', '..');
const SUMS = 'SHA256SUMS';

/** The Rust target of this computer. */
function hostTarget() {
  const about = execFileSync('rustc', ['-vV'], { encoding: 'utf8' });
  const host = about.match(/^host: (\S+)$/m)?.[1];
  if (!host) throw Error('rustc did not name the target of this computer.');
  return host;
}

function build(target) {
  const options = ['build', '--release', '--locked', '--package', 'pinler', '--bin', 'pinler', '--target', target];
  execFileSync('cargo', options, { cwd: ROOT, stdio: 'inherit' });
}

/** The program as cargo wrote it. */
function builtProgram(build) {
  const folder = process.env.CARGO_TARGET_DIR ?? join(ROOT, 'target');
  const program = join(folder, build.target, 'release', programOf(build));
  if (!existsSync(program)) throw Error(`${program} is not there. Build it first, or leave out --no-build.`);
  return program;
}

/** The licence files of every library the program carries, as `scripts/crate-notices.mjs` writes them. */
function notices(target) {
  const folder = mkdtempSync(join(tmpdir(), 'pinler-notices-'));
  try {
    const script = join(ROOT, 'scripts', 'crate-notices.mjs');
    execFileSync(process.execPath, [script, 'pinler', target, folder], { cwd: ROOT, stdio: 'inherit' });
    return filesUnder(folder).map((path) => ({
      name: `notices/${relative(folder, path).replaceAll('\\', '/')}`,
      bytes: readFileSync(path),
      mode: 0o644,
    }));
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

function filesUnder(folder) {
  const entries = readdirSync(folder, { withFileTypes: true, recursive: true });
  const files = entries.filter((entry) => entry.isFile()).map((entry) => join(entry.parentPath, entry.name));
  return files.sort();
}

/** The files of the archive: the program, the licence, the guide and the notices. */
export function contentsOf(build, program, extra) {
  const text = (path) => readFileSync(join(ROOT, path));
  return [
    { name: programOf(build), bytes: program, mode: 0o755 },
    { name: 'LICENSE', bytes: text('LICENSE'), mode: 0o644 },
    { name: 'NOTICE', bytes: text('NOTICE'), mode: 0o644 },
    { name: 'README.md', bytes: text(join('docs', 'cli.md')), mode: 0o644 },
    ...extra,
  ];
}

/** The checksums file with the line of `name` set to `sum`, the others kept, in the order of their names. */
export function withSum(listed, name, sum) {
  const lines = listed.split('\n').filter((line) => line.trim() !== '');
  const others = lines.filter((line) => line.split(/\s+/)[1]?.replace(/^\*/, '') !== name);
  const all = [...others, `${sum}  ${name}`];
  all.sort((a, b) => a.split(/\s+/)[1].localeCompare(b.split(/\s+/)[1], 'en'));
  return `${all.join('\n')}\n`;
}

/** The npm package of one system, with the program in `bin/`. */
export function platformPackage(build, workspace, publishable) {
  const manifest = {
    name: npmPackageOf(build),
    version: workspace.version,
    description: `The pinler command line tool for ${build.os} on ${build.cpu}.`,
    license: workspace.license,
    repository: workspace.repository,
    os: [build.os],
    cpu: [build.cpu],
    files: ['bin', 'LICENSE', 'NOTICE'],
    preferUnplugged: true,
  };
  if (!publishable) manifest.private = true;
  return manifest;
}

function writePlatformPackage(out, build, program, workspace, publishable) {
  const folder = join(out, 'npm', npmPackageOf(build).split('/')[1]);
  mkdirSync(join(folder, 'bin'), { recursive: true });
  const manifest = platformPackage(build, workspace, publishable);
  writeFileSync(join(folder, 'package.json'), `${JSON.stringify(manifest, null, 2)}\n`);
  writeFileSync(join(folder, 'bin', programOf(build)), program, { mode: 0o755 });
  for (const name of ['LICENSE', 'NOTICE']) writeFileSync(join(folder, name), readFileSync(join(ROOT, name)));
  return folder;
}

function main() {
  const { values } = parseArgs({
    options: {
      target: { type: 'string' },
      'no-build': { type: 'boolean', default: false },
      out: { type: 'string', default: join(ROOT, 'dist', 'cli') },
      publishable: { type: 'boolean', default: false },
    },
  });
  const chosen = buildOf(values.target ?? hostTarget());
  if (!values['no-build']) build(chosen.target);
  const workspace = workspaceOf(ROOT);
  const program = readFileSync(builtProgram(chosen));
  const files = contentsOf(chosen, program, notices(chosen.target));
  const archive = chosen.os === 'win32' ? zip(files) : tarGz(files);
  const name = archiveOf(chosen);
  mkdirSync(values.out, { recursive: true });
  writeFileSync(join(values.out, name), archive);
  const sum = createHash('sha256').update(archive).digest('hex');
  const sums = join(values.out, SUMS);
  const listed = existsSync(sums) ? readFileSync(sums, 'utf8') : '';
  writeFileSync(sums, withSum(listed, name, sum));
  const npm = writePlatformPackage(values.out, chosen, program, workspace, values.publishable);
  const size = (archive.length / 1024 / 1024).toFixed(1);
  console.info(`${join(values.out, name)}: ${size} MB, sha256 ${sum}`);
  console.info(`${npm}: the npm package of ${chosen.os} ${chosen.cpu}`);
  console.info(`Next: node ${relative(ROOT, join(dirname(import.meta.filename), 'npm.mjs'))} writes the package that installs it.`);
}

if (import.meta.main) main();
