#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Keeps the names of the agent tools. Programs of other people call a tool by its name, so no name changes unseen.
//
//   node tools/check-tool-names.mjs [folder]      checks the repository, or the given folder
//   node tools/check-tool-names.mjs --write       moves the names the API document has to `present`
//   node tools/check-tool-names.mjs --self-test   planted mistakes; each one has to be refused
//
// contracts/tools/names.json lists in `present` the tools of this build and in `to_come` those of the old server that are
// not built yet. A name leaves the file only when its row in port/tools.csv says it is replaced or not needed.
import { existsSync } from 'node:fs';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { readCsv } from './csv.mjs';
import { repository, runGuard } from './lib/guard.mjs';

const namesFile = 'contracts/tools/names.json';
const apiDocument = 'contracts/openapi/pinler-api.v1.json';
const methods = new Set(['get', 'post', 'put', 'patch', 'delete']);
const leaves = new Set(['replaced', 'not needed']);

const readJson = async (file) => JSON.parse(await readFile(file, 'utf8'));
// The document is written with the first operation.
const readDocument = async (file) => (existsSync(file) ? readJson(file) : { paths: {} });

// Every operation is a tool or says why it is none. A tool of code alone has no operation; the document lists it apart.
function toolsOf(document) {
  const tools = (document['x-pinler-lone-tools'] ?? []).map(({ name }) => name);
  const silent = [];
  for (const [path, item] of Object.entries(document.paths ?? {})) {
    for (const [method, operation] of Object.entries(item)) {
      if (!methods.has(method)) continue;
      const { name, exempt } = operation['x-pinler-tool'] ?? {};
      if (name) tools.push(name);
      else if (!exempt) silent.push(method.toUpperCase() + ' ' + path);
    }
  }
  return { tools, silent };
}

function listProblems(list, names) {
  const isSorted = names.every((name, at) => at === 0 || names[at - 1] < name);
  return isSorted ? [] : [namesFile + ': `' + list + '` is not in order, or has a name twice'];
}

export async function check(folder) {
  const { present, to_come: toCome } = await readJson(join(folder, namesFile));
  const { tools, silent } = toolsOf(await readDocument(join(folder, apiDocument)));
  const ledger = join(folder, 'port/tools.csv');
  const rows = existsSync(ledger) ? await readCsv(ledger) : [];
  const [built, listed, waiting] = [new Set(tools), new Set(present), new Set(toCome)];
  const problems = [...listProblems('present', present), ...listProblems('to_come', toCome)];
  problems.push(...silent.map((operation) => operation + ' is no tool and says nowhere why'));
  problems.push(...tools.filter((name) => !listed.has(name)).map((name) => name + ' is a tool of this build and not in `present`'));
  problems.push(...present.filter((name) => !built.has(name)).map((name) => name + ' is in `present` and no tool of this build'));
  problems.push(...toCome.filter((name) => built.has(name)).map((name) => name + ' is built and still in `to_come`'));
  for (const { tool, status } of rows) {
    const isListed = listed.has(tool) || waiting.has(tool);
    if (!isListed && !leaves.has(status)) problems.push(tool + ' was a tool of the old server and is in no list');
  }
  return { problems, summary: present.length + ' tools are there, ' + toCome.length + ' are to come' };
}

async function write(folder) {
  const file = join(folder, namesFile);
  const { present, to_come: toCome } = await readJson(file);
  const { tools } = toolsOf(await readDocument(join(folder, apiDocument)));
  const now = [...new Set([...present, ...tools])].sort();
  const names = { present: now, to_come: toCome.filter((name) => !now.includes(name)) };
  await writeFile(file, JSON.stringify(names, null, 2) + '\n');
}

const operation = (name) => ({ 'x-pinler-tool': { name } });
const tree = ({ names, paths, rows = [], lone }) => ({
  [namesFile]: JSON.stringify(names),
  [apiDocument]: JSON.stringify({ paths, ...(lone ? { 'x-pinler-lone-tools': lone } : {}) }),
  'port/tools.csv': ['tool,status', ...rows.map((row) => row.join(',')), ''].join('\n'),
});
const words = { '/v1/words': { get: operation('list_words'), post: { 'x-pinler-tool': { exempt: { reason: 'It takes a secret.' } } } } };
const inOrder = { names: { present: ['list_words'], to_come: ['add_word'] }, paths: words, rows: [['list_words', 'ported'], ['add_word', 'open']] };
const planted = [
  { name: 'in order', files: tree(inOrder) },
  { name: 'before the first operation', files: { [namesFile]: JSON.stringify({ present: [], to_come: ['add_word'] }) } },
  { name: 'a tool of code alone', files: tree({ ...inOrder, names: { present: ['add_word', 'list_words'], to_come: [] }, lone: [{ name: 'add_word' }] }) },
  { name: 'a tool of code alone nobody listed', files: tree({ ...inOrder, lone: [{ name: 'add_word' }] }), expect: /add_word is a tool of this build and not in `present`/ },
  { name: 'a name that went away with a reason', files: tree({ ...inOrder, rows: [...inOrder.rows, ['old_word', 'not needed']] }) },
  { name: 'a new tool nobody listed', files: tree({ ...inOrder, names: { present: [], to_come: ['add_word', 'list_words'] } }), expect: /list_words is a tool of this build and not in `present`/ },
  { name: 'a tool that disappeared', files: tree({ ...inOrder, paths: {} }), expect: /list_words is in `present` and no tool of this build/ },
  { name: 'a tool in both lists', files: tree({ ...inOrder, names: { present: ['list_words'], to_come: ['add_word', 'list_words'] } }), expect: /list_words is built and still in `to_come`/ },
  { name: 'an old name that was dropped', files: tree({ ...inOrder, names: { present: ['list_words'], to_come: [] } }), expect: /add_word was a tool of the old server and is in no list/ },
  { name: 'an operation that says nothing', files: tree({ ...inOrder, paths: { ...words, '/v1/more': { get: {} } } }), expect: /GET \/v1\/more is no tool and says nowhere why/ },
  { name: 'a name twice', files: tree({ ...inOrder, names: { present: ['list_words'], to_come: ['add_word', 'add_word'] } }), expect: /`to_come` is not in order/ },
];

if (process.argv[2] === '--write') await write(repository);
else await runGuard({ name: 'tool names', check, planted });
