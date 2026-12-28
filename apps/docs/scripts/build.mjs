// SPDX-License-Identifier: Apache-2.0
// Builds the public edition into `build/`, then, where the folder `held/` is present, the held edition into
// `build-held/`. The docs image never sees `held/`, so it builds the public edition only.
//
//   node scripts/build.mjs            both editions
//   node scripts/build.mjs public     the public edition
//   node scripts/build.mjs held       the held edition
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { writeEdition } from './compose-edition.mjs';

const app = join(dirname(fileURLToPath(import.meta.url)), '..');
const docusaurus = createRequire(join(app, 'package.json')).resolve('@docusaurus/core/bin/docusaurus.mjs');

function build(edition, outDir) {
  const environment = { ...process.env, PINLER_DOCS_EDITION: edition };
  const run = spawnSync(process.execPath, [docusaurus, 'build', '--out-dir', outDir], {
    cwd: app,
    env: environment,
    stdio: 'inherit'
  });
  if (run.status !== 0) process.exit(run.status ?? 1);
}

const wished = process.argv[2] ?? 'both';
if (wished === 'public' || wished === 'both') build('public', 'build');
if (wished === 'held' || (wished === 'both' && existsSync(join(app, 'held')))) {
  writeEdition(app);
  build('held', 'build-held');
}
