// SPDX-License-Identifier: Apache-2.0
// The systems the program `pinler` is built for, and the names its archives and npm packages take there.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

/** Each build: the Rust target, and the system and processor as Node names them. */
export const TARGETS = [
  { target: 'x86_64-unknown-linux-gnu', os: 'linux', cpu: 'x64' },
  { target: 'aarch64-unknown-linux-gnu', os: 'linux', cpu: 'arm64' },
  { target: 'x86_64-apple-darwin', os: 'darwin', cpu: 'x64' },
  { target: 'aarch64-apple-darwin', os: 'darwin', cpu: 'arm64' },
  { target: 'x86_64-pc-windows-msvc', os: 'win32', cpu: 'x64' },
  { target: 'x86_64-pc-windows-gnu', os: 'win32', cpu: 'x64' },
  { target: 'aarch64-pc-windows-msvc', os: 'win32', cpu: 'arm64' },
];

/** The scope of the npm packages. */
export const SCOPE = '@ever-pinler';

/** The build for a Rust target. */
export function buildOf(target) {
  const build = TARGETS.find((one) => one.target === target);
  if (!build) {
    const known = TARGETS.map((one) => one.target).join(', ');
    throw Error(`There is no build of pinler for ${target}. Known: ${known}.`);
  }
  return build;
}

/** The name of the program in a build. */
export function programOf({ os }) {
  return os === 'win32' ? 'pinler.exe' : 'pinler';
}

/** The name of the archive of a build: `pinler-<target>.tar.gz`, or `.zip` for Windows. */
export function archiveOf({ target, os }) {
  const ending = os === 'win32' ? 'zip' : 'tar.gz';
  return `pinler-${target}.${ending}`;
}

/** The npm package that carries the program of a build. */
export function npmPackageOf({ os, cpu }) {
  return `${SCOPE}/cli-${os}-${cpu}`;
}

/** The version, licence and repository of the workspace, from its manifest. */
export function workspaceOf(root) {
  const manifest = readFileSync(join(root, 'Cargo.toml'), 'utf8');
  const section = manifest.split(/^\[workspace\.package\]$/m)[1]?.split(/^\[/m)[0] ?? '';
  const value = (name) => section.match(new RegExp(`^${name}\\s*=\\s*"([^"]*)"`, 'm'))?.[1];
  const found = { version: value('version'), license: value('license'), repository: value('repository') };
  const missing = Object.entries(found).filter(([, text]) => !text).map(([name]) => name);
  if (missing.length > 0) throw Error(`Cargo.toml names no ${missing.join(', ')} in [workspace.package].`);
  return found;
}
