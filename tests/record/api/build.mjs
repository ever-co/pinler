// SPDX-License-Identifier: Apache-2.0
// Makes tests/golden/api from two recordings of the old API tests, and lists what they leave without an example.
//   node tests/record/api/build.mjs --first <raw folder> --second <raw folder> [--old <checkout>] [--out <folder>]
import { execFileSync } from 'node:child_process';
import { mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { readCsv } from '../../../tools/csv.mjs';
import { countOperations, textsWithoutExample } from './coverage.mjs';
import { examplesOf } from './examples.mjs';
import { writtenIn } from './marks.mjs';

const repository = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
const { values } = parseArgs({ options: {
  first: { type: 'string' },
  second: { type: 'string' },
  old: { type: 'string', default: resolve(repository, '../pinler-old') },
  out: { type: 'string', default: join(repository, 'tests/golden/api') },
} });
if (!values.first || !values.second) throw new Error('Name both recordings with --first and --second.');

async function sourceText(checkout) {
  const listed = execFileSync('git', ['-C', checkout, 'ls-files', 'apps/api', 'packages'], { encoding: 'utf8' }).split('\n');
  const readable = listed.filter((file) => /\.(ts|mjs|cjs|json|sql)$/.test(file));
  return (await Promise.all(readable.map((file) => readFile(join(checkout, file), 'utf8')))).join('\n');
}

async function rawLines(folder, file) {
  return (await readFile(join(folder, file), 'utf8')).trim().split('\n').map((line) => JSON.parse(line));
}

// The tests build their made-up tokens from a prefix and one repeated letter. Written out, a scanner would take them for real.
const madeUpToken = /\b(gh[a-z]_)(\w)(\2{30,})/g;
const asLine = (example) => JSON.stringify(example).replace(madeUpToken, (_, prefix, letter, rest) => prefix + '<' + (rest.length + 1) + ' times ' + letter + '>');
const asText = (examples) => examples.map(asLine).join('\n') + '\n';

const source = await sourceText(resolve(values.old));
const folders = [resolve(values.first), resolve(values.second)];
const recorded = (await readdir(folders[0])).filter((file) => file.endsWith('.jsonl')).sort();
const out = resolve(values.out);
await rm(out, { recursive: true, force: true });
await mkdir(out, { recursive: true });

const isWritten = writtenIn(source);
const all = [];
const unlike = [];
for (const file of recorded) {
  const [first, second] = await Promise.all(folders.map((folder) => rawLines(folder, file)));
  const { examples, unmatched } = examplesOf(first, second, isWritten);
  unlike.push(...unmatched.map((exchange) => ({ file, ...exchange })));
  if (examples.length) await writeFile(join(out, file), asText(examples));
  all.push(...examples);
}

const operations = countOperations(all, await readCsv(join(repository, 'port/operations.csv')));
const texts = textsWithoutExample(all, await readCsv(join(repository, 'port/texts.csv')));
// An answer that depends on the moment it was asked for, such as a list of runs that are just being worked on.
const leftOut = new Set(unlike.map(({ file, test, request }) => [file, test, request.method, request.path.replace(/[0-9a-f-]{36}/g, '{id}')].join(' | ')));
await writeFile(join(out, 'operations.json'), JSON.stringify({ leftOut: [...leftOut], ...operations }, null, 1) + '\n');
await writeFile(join(out, 'texts-without-example.json'), JSON.stringify(texts, null, 1) + '\n');

const withoutText = Object.values(texts).flatMap((files) => Object.values(files)).flat().length;
console.info(all.length + ' examples from ' + recorded.length + ' test files, ' + operations.withoutExample.length
  + ' operations without one, ' + withoutText + ' texts in no answer, ' + leftOut.size + ' left out');
