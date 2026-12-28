// SPDX-License-Identifier: Apache-2.0
//   node tests/golden/generate.mjs [--check] [--old <built checkout of the branch old>] [folders]
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { drift, generatorFolders, write } from './frame.mjs';

const root = dirname(fileURLToPath(import.meta.url));
const { values, positionals } = parseArgs({ allowPositionals: true, options: {
  check: { type: 'boolean', default: false },
  old: { type: 'string', default: resolve(root, '../../../pinler-old') },
} });
const names = positionals.length ? positionals : await generatorFolders(root);
const oldCode = resolve(values.old);

async function check(name) {
  const changed = await drift(join(root, name), oldCode);
  if (!changed.length) return name + ' equals the old code';
  process.exitCode = 1;
  return name + ' differs from the old code in ' + changed.join(', ');
}

for (const name of names) {
  const result = values.check ? await check(name) : name + ': ' + (await write(join(root, name), oldCode)) + ' files';
  console.info(result);
}
