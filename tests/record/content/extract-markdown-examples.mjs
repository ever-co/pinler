// SPDX-License-Identifier: Apache-2.0
// Takes the Markdown inputs of the examples of both Markdown specifications out of the tests of the crate pulldown-cmark
// (MIT, see CREDITS.md), and writes them to markdown-examples.json beside this file. Only the inputs are kept: what the
// old code makes of them is written by the generator of tests/golden/content.
//
//   node tests/record/content/extract-markdown-examples.mjs <folder of pulldown-cmark-0.13.6 in the cargo registry>
import { readFile, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const [crate] = process.argv.slice(2);
if (!crate) throw new Error('Name the folder of the crate pulldown-cmark 0.13.6.');

const parts = [
  { part: 'markdown', file: 'spec.rs' },
  { part: 'github-tables', file: 'gfm_table.rs' },
  { part: 'github-strikethrough', file: 'gfm_strikethrough.rs' },
  { part: 'github-task-lists', file: 'gfm_tasklist.rs' },
];

// Each test of a generated file holds `fn <name>_test_<n>()` and its input as `let original = r##"..."##;`.
const testPattern = /fn (\w+_test_\d+)\(\) \{\n    let original = r##"([\s\S]*?)"##;/g;

async function examplesOf({ part, file }) {
  const source = await readFile(join(crate, 'tests', 'suite', file), 'utf8');
  const examples = [...source.replaceAll('\r\n', '\n').matchAll(testPattern)].map(([, name, markdown]) => ({ part, name, markdown }));
  if (!examples.length) throw new Error(file + ' holds no example.');
  return examples;
}

const examples = (await Promise.all(parts.map(examplesOf))).flat();
const lines = examples.map((example) => JSON.stringify(example));
const text = '{\n"from": "pulldown-cmark 0.13.6, tests/suite",\n"examples": [\n' + lines.join(',\n') + '\n]\n}\n';
await writeFile(join(here, 'markdown-examples.json'), text);
console.info(examples.length + ' examples');
