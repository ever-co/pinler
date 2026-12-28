// SPDX-License-Identifier: Apache-2.0
// Runs one part of the extension generator in a process of its own: the old registries hold only what the old code and
// this part put in, and no setting of this computer reaches the old code.
//
//   node child.mjs <old checkout> <part file> <function> <result file> [standing moment]
import { writeFile } from 'node:fs/promises';
import { registerHooks } from 'node:module';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { during } from '../../golden/frame.mjs';

const [oldCode, partFile, name, resultFile, moment] = process.argv.slice(2);

// Names an old file keeps to itself. They are added to the one copy of the module the old code uses, so a part reads
// the same registry the old functions fill. The file on disk stays as it is.
const hidden = new Map([
  ['packages/providers/dist/rules.js', ['pageRules', 'recommendationRules']],
  ['packages/providers/dist/sitemaps.js', ['discoveryLimits', 'hubPages']],
  ['packages/providers/dist/crawler.js', ['maxBytes']],
  ['packages/providers/dist/searchapi-resolve.js', ['batchLimit']],
  ['packages/providers/dist/structured-page.js', ['limits']],
  ['packages/providers/dist/serpapi.js', ['searchTimeoutMs']],
]);

registerHooks({
  load(url, context, next) {
    const loaded = next(url, context);
    if (!url.startsWith('file:')) return loaded;
    const path = new URL(url).pathname;
    const entry = [...hidden].find(([end]) => path.endsWith('/' + end));
    if (!entry) return loaded;
    return { ...loaded, source: String(loaded.source) + '\nexport { ' + entry[1].join(', ') + ' };\n' };
  },
});

const old = (path) => import(pathToFileURL(join(oldCode, path)).href);
const part = await import(pathToFileURL(partFile).href);
const standing = moment ? moment : undefined;
const value = await during({ moment: standing }, () => part[name]({ old, oldCode }));
await writeFile(resultFile, JSON.stringify(value));
