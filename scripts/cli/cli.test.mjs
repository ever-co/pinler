// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { crc32, gunzipSync, inflateRawSync } from 'node:zlib';

import { tarGz, zip } from './archive.mjs';
import { launcherPackage, systemPackages } from './npm.mjs';
import { platformPackage, withSum } from './package.mjs';
import { TARGETS, archiveOf, buildOf, npmPackageOf, programOf, workspaceOf } from './targets.mjs';

const ROOT = join(import.meta.dirname, '..', '..');
const FILES = [
  { name: 'pinler', bytes: Buffer.from('#!/bin/sh\necho pinler 0.1.0\n'), mode: 0o755 },
  { name: 'notices/texts/abc', bytes: Buffer.alloc(700, 'x'), mode: 0o644 },
];

/** The entries of a gzip tar, read back. */
function readTar(archive) {
  const bytes = gunzipSync(archive);
  const entries = [];
  let at = 0;
  while (bytes.subarray(at, at + 512).some((byte) => byte !== 0)) {
    const header = bytes.subarray(at, at + 512);
    const field = (start, length) => header.subarray(start, start + length).toString('latin1').replace(/\0.*$/s, '');
    const size = Number.parseInt(field(124, 12), 8);
    const stored = Number.parseInt(field(148, 8), 8);
    const sum = Buffer.concat([header.subarray(0, 148), Buffer.alloc(8, ' '), header.subarray(156)]).reduce((a, b) => a + b, 0);
    entries.push({ name: field(0, 100), mode: Number.parseInt(field(100, 8), 8), sumIsRight: sum === stored, bytes: bytes.subarray(at + 512, at + 512 + size) });
    at += 512 + Math.ceil(size / 512) * 512;
  }
  return { entries, endsWell: bytes.length - at === 1024 };
}

/** The entries of a zip, read back from its local headers. */
function readZip(archive) {
  const entries = [];
  let at = 0;
  while (archive.readUInt32LE(at) === 0x04034b50) {
    const packedSize = archive.readUInt32LE(at + 18);
    const nameLength = archive.readUInt16LE(at + 26);
    const name = archive.subarray(at + 30, at + 30 + nameLength).toString('utf8');
    const start = at + 30 + nameLength;
    const bytes = inflateRawSync(archive.subarray(start, start + packedSize));
    entries.push({ name, bytes, sumIsRight: crc32(bytes) === archive.readUInt32LE(at + 14) });
    at = start + packedSize;
  }
  const end = archive.subarray(archive.length - 22);
  return { entries, count: end.readUInt16LE(10), endsWell: end.readUInt32LE(0) === 0x06054b50 };
}

test('a tar keeps the names, the modes and the bytes, and is the same each time', () => {
  const archive = tarGz(FILES);
  const { entries, endsWell } = readTar(archive);
  assert.ok(endsWell);
  assert.deepEqual(entries.map(({ name, mode }) => [name, mode]), [['pinler', 0o755], ['notices/texts/abc', 0o644]]);
  assert.ok(entries.every((entry) => entry.sumIsRight));
  assert.deepEqual(entries[1].bytes, FILES[1].bytes);
  assert.deepEqual(tarGz(FILES), archive);
});

test('a zip keeps the names and the bytes, and is the same each time', () => {
  const archive = zip(FILES);
  const { entries, count, endsWell } = readZip(archive);
  assert.ok(endsWell);
  assert.equal(count, 2);
  assert.deepEqual(entries.map(({ name }) => name), ['pinler', 'notices/texts/abc']);
  assert.ok(entries.every((entry) => entry.sumIsRight));
  assert.deepEqual(entries[0].bytes, FILES[0].bytes);
  assert.deepEqual(zip(FILES), archive);
});

test('each system has its archive, its program and its npm package', () => {
  const windows = buildOf('x86_64-pc-windows-msvc');
  assert.equal(archiveOf(windows), 'pinler-x86_64-pc-windows-msvc.zip');
  assert.equal(programOf(windows), 'pinler.exe');
  assert.equal(npmPackageOf(windows), '@ever-pinler/cli-win32-x64');
  assert.equal(archiveOf(buildOf('aarch64-apple-darwin')), 'pinler-aarch64-apple-darwin.tar.gz');
  assert.throws(() => buildOf('riscv64gc-unknown-linux-gnu'), /no build of pinler/);
  const systems = new Set(TARGETS.map(({ os }) => os));
  assert.deepEqual([...systems].sort(), ['darwin', 'linux', 'win32']);
});

test('the checksums keep one line per archive', () => {
  const first = withSum('', 'pinler-b.tar.gz', 'b1');
  const second = withSum(first, 'pinler-a.zip', 'a1');
  const third = withSum(second, 'pinler-b.tar.gz', 'b2');
  assert.equal(third, 'a1  pinler-a.zip\nb2  pinler-b.tar.gz\n');
});

test('the npm packages name each system and stay private unless asked', () => {
  const workspace = workspaceOf(ROOT);
  const launcher = launcherPackage(workspace, false);
  assert.equal(launcher.private, true);
  assert.equal(launcher.name, 'ever-pinler-cli');
  assert.deepEqual(launcher.bin, {
    pinler: 'bin/pinler.js',
    'ever-pinler': 'bin/pinler.js',
    'ever-pinler-cli': 'bin/pinler.js',
  });
  assert.deepEqual(Object.keys(launcher.optionalDependencies), systemPackages());
  assert.ok(Object.values(launcher.optionalDependencies).every((version) => version === workspace.version));
  assert.equal(systemPackages().length, 6);
  const linux = platformPackage(buildOf('x86_64-unknown-linux-gnu'), workspace, true);
  assert.deepEqual([linux.os, linux.cpu, linux.private], [['linux'], ['x64'], undefined]);
  assert.equal(linux.license, workspace.license);
  for (const pkg of [launcher, linux]) {
    assert.equal(pkg.license, 'Apache-2.0');
    assert.ok(pkg.files.includes('LICENSE'));
    assert.ok(pkg.files.includes('NOTICE'));
  }
});

test('the launcher starts the program of its system and ends as it ends', () => {
  const folder = mkdtempSync(join(tmpdir(), 'pinler-npm-'));
  try {
    const modules = join(folder, 'node_modules', '@ever-pinler');
    const program = process.platform === 'win32' ? 'pinler.exe' : 'pinler';
    const system = join(modules, `cli-${process.platform}-${process.arch}`, 'bin');
    mkdirSync(system, { recursive: true });
    mkdirSync(join(modules, 'cli', 'bin'), { recursive: true });
    copyFileSync(process.execPath, join(system, program));
    const launcher = join(modules, 'cli', 'bin', 'pinler.js');
    copyFileSync(join(import.meta.dirname, 'pinler.js'), launcher);
    writeFileSync(join(modules, 'cli', 'package.json'), '{ "type": "module" }\n');
    const ran = spawnSync(process.execPath, [launcher, '-e', 'process.exit(6)'], { encoding: 'utf8' });
    assert.equal(ran.status, 6, ran.stderr);
    rmSync(join(system, program));
    const missing = spawnSync(process.execPath, [launcher, 'whoami'], { encoding: 'utf8' });
    assert.equal(missing.status, 2);
    assert.match(missing.stderr, /no build for/);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
});

test('the installer checks the download before it installs', () => {
  const folder = mkdtempSync(join(tmpdir(), 'pinler-install-'));
  try {
    const from = join(folder, 'from');
    const into = join(folder, 'bin');
    mkdirSync(from);
    const archive = tarGz(FILES);
    const name = 'pinler-x86_64-unknown-linux-gnu.tar.gz';
    writeFileSync(join(from, name), archive);
    const environment = { ...process.env, PINLER_INSTALL_FROM: from, PINLER_INSTALL_DIR: into, PINLER_INSTALL_TARGET: 'x86_64-unknown-linux-gnu' };
    const install = () => spawnSync('sh', [join(import.meta.dirname, 'install.sh')], { encoding: 'utf8', env: environment });

    writeFileSync(join(from, 'SHA256SUMS'), withSum('', name, '0'.repeat(64)));
    const refused = install();
    assert.equal(refused.status, 1);
    assert.match(refused.stderr, /does not match its checksum/);
    assert.ok(!existsSync(join(into, 'pinler')));

    const sum = createHash('sha256').update(archive).digest('hex');
    writeFileSync(join(from, 'SHA256SUMS'), withSum('', name, sum));
    const done = install();
    assert.equal(done.status, 0, done.stderr);
    assert.match(done.stdout, /Next: pinler login/);
    assert.deepEqual(readFileSync(join(into, 'pinler')), FILES[0].bytes);
    assert.deepEqual(readFileSync(join(into, 'ever-pinler')), FILES[0].bytes);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
});

test('the installer for Windows reads as PowerShell', () => {
  const script = readFileSync(join(import.meta.dirname, 'install.ps1'), 'utf8');
  assert.match(script, /Get-FileHash -Algorithm SHA256/);
  assert.match(script, /pinler-\$target\.zip/);
  assert.match(script, /Join-Path \$into 'ever-pinler\.exe'/);
  const shell = ['pwsh', 'powershell'].find((one) => spawnSync(one, ['-NoProfile', '-Command', 'exit 0']).status === 0);
  if (shell) {
    const parse = `$errors = $null; [System.Management.Automation.Language.Parser]::ParseFile('${join(import.meta.dirname, 'install.ps1')}', [ref]$null, [ref]$errors) | Out-Null; exit $errors.Count`;
    const parsed = execFileSync(shell, ['-NoProfile', '-Command', parse], { encoding: 'utf8' });
    assert.equal(parsed.trim(), '');
  }
});
