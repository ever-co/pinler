// SPDX-License-Identifier: Apache-2.0
// Refuses a ledger in port/ that claims more than the repository holds. `node tools/check-port-ledger.mjs [folder]`
//
// A closed row names in `target` the files that do the work now, and in `proof` the tests that show it, as
// `path/to/test.rs` or `path/to/test.rs::name of the case`. Several are separated by `;`. A row that is `replaced` ends
// its proof with ` | ` and a sentence on the new way. A row that is `not needed` has only a sentence, saying why.
import { existsSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { operationOfTemplate } from './api-document.mjs';
import { startedAs } from './lib/self-test.mjs';
import { builtProblems, readBuilt, readLedger, tables } from './port-ledger.mjs';
import { pageProblems } from './port-status.mjs';
import { waitsFor } from './waiting-tests.mjs';

const apiDocument = 'contracts/openapi/pinler-api.v1.json';
const toolNames = 'contracts/tools/names.json';
const statuses = ['open', 'ported', 'replaced', 'not needed'];
const shortestSentence = 3;

const list = (value) => value.split(';').map((item) => item.trim()).filter(Boolean);
const isSentence = (value) => value.trim().split(/\s+/).length >= shortestSentence;

function splitProof(row) {
  const at = row.proof.indexOf(' | ');
  if (at < 0) return { tests: list(row.proof), sentence: '' };
  return { tests: list(row.proof.slice(0, at)), sentence: row.proof.slice(at + 3) };
}

function repositoryReader(root) {
  const texts = new Map();
  const read = async (path) => {
    const file = join(root, path);
    return existsSync(file) ? readFile(file, 'utf8') : undefined;
  };
  const text = (path) => {
    if (!texts.has(path)) texts.set(path, read(path));
    return texts.get(path);
  };
  const json = async (path) => {
    const content = await text(path);
    return content === undefined ? undefined : JSON.parse(content);
  };
  return { text, json, exists: (path) => existsSync(join(root, path)) };
}

// A sentence in source code can be cut over lines, hold an escaped quote, or name its values differently.
function holdsText(source, wanted) {
  const plain = (value) => value.replaceAll(/\\\r?\n\s*/g, '').replaceAll(/\\n|\s+/g, ' ').replaceAll(/\\(["'`])/g, '$1');
  const content = plain(source);
  const pieces = plain(wanted).split('{…}').map((piece) => piece.trim()).filter(Boolean);
  let from = 0;
  for (const piece of pieces) {
    const at = content.indexOf(piece, from);
    if (at < 0) return false;
    from = at + piece.length;
  }
  return true;
}

async function isInTargets(row, repository, wanted) {
  for (const target of list(row.target)) {
    const isFolder = repository.exists(target) && !/\.\w+$/.test(target);
    const source = isFolder ? undefined : await repository.text(target);
    if (source !== undefined && holdsText(source, wanted)) return true;
  }
  return false;
}

// What a closed row has to be found in, beside its target.
const presence = {
  async operations(row, repository) {
    const document = await repository.json(apiDocument);
    if (!document) return 'is closed while ' + apiDocument + ' does not exist';
    return operationOfTemplate(document, row.method, row.path) ? undefined : 'is closed and not in ' + apiDocument;
  },
  async tools(row, repository) {
    const names = await repository.json(toolNames);
    if (!names) return 'is closed while ' + toolNames + ' does not exist';
    return names.present.includes(row.tool) ? undefined : 'is closed and not among the tools that are there in ' + toolNames;
  },
  async settings(row, repository) {
    return (await isInTargets(row, repository, row.key)) ? undefined : 'is closed and its name is in no target file';
  },
  async texts(row, repository) {
    return (await isInTargets(row, repository, row.text)) ? undefined : 'is closed and its words are in no target file';
  },
};

async function closedRowProblems(table, row, repository) {
  const problems = [];
  const { tests, sentence } = splitProof(row);
  const targets = list(row.target);
  if (!targets.length) problems.push('has no target');
  for (const target of targets) {
    if (!repository.exists(target)) problems.push('names a target that does not exist: ' + target);
  }
  if (!tests.length) problems.push('has no test');
  for (const test of tests) {
    const [path, name] = test.split('::');
    const source = await repository.text(path);
    if (source === undefined) problems.push('names a test that does not exist: ' + path);
    else if (waitsFor(source)) problems.push('names a test that still waits for spec ' + waitsFor(source) + ': ' + path);
    else if (name && !source.includes(name)) problems.push('names a case that is not in ' + path + ': ' + name);
  }
  if (row.status === 'replaced' && !isSentence(sentence)) problems.push('is replaced and says nowhere how');
  // A replaced operation, tool, setting or text goes by another name now, and its sentence gives it.
  const missing = row.status === 'ported' ? await presence[table]?.(row, repository) : undefined;
  if (missing) problems.push(missing);
  return problems;
}

async function rowProblems(table, row, repository) {
  const problems = [];
  if (!row.owner) problems.push('has no owner');
  if (!statuses.includes(row.status)) return [...problems, 'has an unknown status: "' + row.status + '"'];
  if (row.status === 'not needed' && !isSentence(row.proof)) problems.push('is not needed and says nowhere why');
  const isClosed = row.status === 'ported' || row.status === 'replaced';
  if (isClosed) problems.push(...(await closedRowProblems(table, row, repository)));
  return problems;
}

async function lostBuiltRows(root, ledger) {
  try {
    return builtProblems(ledger, await readBuilt(root));
  } catch (error) {
    return [error.message];
  }
}

export async function checkLedger(root, expected = tables) {
  const repository = repositoryReader(root);
  const ledger = await readLedger(root);
  const problems = await lostBuiltRows(root, ledger);
  for (const [table, rows] of Object.entries(ledger)) {
    const { rows: scanned } = expected[table];
    if (rows.length < scanned) problems.push('port/' + table + '.csv has ' + rows.length + ' rows, the old code has ' + scanned);
    for (const row of rows) {
      const found = await rowProblems(table, row, repository);
      problems.push(...found.map((problem) => 'port/' + table + '.csv: ' + tables[table].name(row) + ' ' + problem));
    }
  }
  return problems;
}

const { isCommand, isSelfTest } = startedAs(import.meta.url, 'port ledger');
if (isCommand && !isSelfTest) {
  const root = resolve(process.argv[2] ?? '.');
  const problems = [...(await checkLedger(root)), ...(await pageProblems(root))];
  for (const problem of problems.slice(0, 200)) console.error(problem);
  if (problems.length > 200) console.error('and ' + (problems.length - 200) + ' more');
  console.info(problems.length ? problems.length + ' problems in the ledger' : 'port ledger: every closed row holds, and the status page is current');
  process.exitCode = problems.length ? 1 : 0;
}
