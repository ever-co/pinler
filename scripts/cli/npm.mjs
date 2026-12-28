// SPDX-License-Identifier: Apache-2.0
// Writes the npm package `ever-pinler-cli`: a small launcher that starts the program from the package of the system it
// runs on. The packages of the systems come from `package.mjs`. It publishes nothing.
//
//   node scripts/cli/npm.mjs [--out dist/cli] [--publishable]
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';

import { TARGETS, npmPackageOf, workspaceOf } from './targets.mjs';

const ROOT = join(import.meta.dirname, '..', '..');

/** The package names of every system, each once. */
export function systemPackages() {
  return [...new Set(TARGETS.map(npmPackageOf))].sort();
}

/** The manifest of the launcher package. Each system package is optional: npm installs the one that fits. */
export function launcherPackage(workspace, publishable) {
  const optional = Object.fromEntries(systemPackages().map((name) => [name, workspace.version]));
  const manifest = {
    name: 'ever-pinler-cli',
    version: workspace.version,
    description: 'The pinler command line tool: Pinler from a terminal, a script or an agent.',
    license: workspace.license,
    repository: workspace.repository,
    type: 'module',
    // `pnpm dlx ever-pinler-cli` needs a command named like the package once there is more than one.
    bin: { pinler: 'bin/pinler.js', 'ever-pinler': 'bin/pinler.js', 'ever-pinler-cli': 'bin/pinler.js' },
    files: ['bin', 'LICENSE', 'NOTICE'],
    engines: { node: '>=20' },
    optionalDependencies: optional,
  };
  if (!publishable) manifest.private = true;
  return manifest;
}

function main() {
  const { values } = parseArgs({
    options: {
      out: { type: 'string', default: join(ROOT, 'dist', 'cli') },
      publishable: { type: 'boolean', default: false },
    },
  });
  const workspace = workspaceOf(ROOT);
  const folder = join(values.out, 'npm', 'cli');
  mkdirSync(join(folder, 'bin'), { recursive: true });
  const manifest = launcherPackage(workspace, values.publishable);
  writeFileSync(join(folder, 'package.json'), `${JSON.stringify(manifest, null, 2)}\n`);
  copyFileSync(join(import.meta.dirname, 'pinler.js'), join(folder, 'bin', 'pinler.js'));
  for (const name of ['LICENSE', 'NOTICE']) copyFileSync(join(ROOT, name), join(folder, name));
  writeFileSync(join(folder, 'README.md'), readFileSync(join(ROOT, 'docs', 'cli.md')));
  const missing = systemPackages().filter((name) => !existsSync(join(values.out, 'npm', name.split('/')[1])));
  console.info(`${folder}: ${manifest.name} ${manifest.version}`);
  if (missing.length > 0) console.info(`Not built here yet: ${missing.join(', ')}.`);
}

if (import.meta.main) main();
