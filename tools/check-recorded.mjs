// SPDX-License-Identifier: Apache-2.0
// Compares what the old API was asked and answered, recorded in tests/golden/api, with the document of the new API.
//
//   node tools/check-recorded.mjs                  fails when an operation that is ported differs
//   node tools/check-recorded.mjs --owner 026      shows also what the open operations of one part still miss
//   node tools/check-recorded.mjs --owner all      the same for every part
//
// Options: --document <file> for another document, --root <folder> for another repository.
//
// An operation counts as ported when its row in port/operations.csv says so: from then on it may differ in nothing. A
// difference that is wanted has a row in port/api-changes.csv with the operation, the difference as this command prints it
// and a sentence saying why.
import { existsSync } from 'node:fs';
import { readFile, readdir } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { operationOfRequest, operationOfTemplate, resolve as follow } from './api-document.mjs';
import { readCsv } from './csv.mjs';
import { startedAs } from './lib/self-test.mjs';
import { differences } from './schema-check.mjs';

const apiDocument = 'contracts/openapi/pinler-api.v1.json';
const examplesFolder = 'tests/golden/api';
const changesFile = 'port/api-changes.csv';
const shortestSentence = 3;
// They belong to the connection, to signing in or to the way between the web app and the API, and to no operation.
const commonHeaders = new Set(['accept', 'authorization', 'content-type', 'cookie', 'origin', 'x-forwarded-for', 'x-pinler-auth-relay']);

const mediaType = (value) => (value ?? '').split(';')[0].trim().toLowerCase();
const operationName = ({ method, path }) => method + ' ' + path;

// A value in an address is written as text, whatever it stands for.
function readParameter(text, schema, document) {
  const { type } = follow(document, schema) ?? {};
  const types = [type].flat();
  const isNumber = types.some((name) => name === 'integer' || name === 'number') && text.trim() !== '' && Number.isFinite(Number(text));
  if (isNumber) return Number(text);
  if (types.includes('boolean') && (text === 'true' || text === 'false')) return text === 'true';
  return text;
}

function parameterDifferences(given, place, { parameters }, document) {
  const declared = parameters.filter((parameter) => parameter.in === place);
  const nameOf = (name) => (place === 'header' ? name.toLowerCase() : name);
  const known = new Set(declared.map(({ name }) => nameOf(name)));
  const found = [...new Set(given.map(([name]) => name))].filter((name) => !known.has(name))
    .map((name) => place + ' ' + name + ' is not in the document');
  for (const { name, required, schema } of declared) {
    const values = given.filter(([other]) => other === nameOf(name)).map(([, value]) => value);
    if (required && !values.length) found.push(place + ' ' + name + ' is missing in the recording');
    if (!values.length || !schema) continue;
    const isList = [follow(document, schema).type].flat().includes('array');
    const items = isList ? follow(document, schema).items : schema;
    const read = values.map((value) => readParameter(value, items, document));
    const compared = isList ? differences(read, schema, document) : differences(read.at(-1), schema, document);
    found.push(...compared.map(({ text }) => place + ' ' + name + ' ' + text));
  }
  return found;
}

function bodyDifferences(body, type, content, document) {
  const described = content?.[type];
  if (!body) return content && Object.keys(content).length ? ['body is missing in the recording'] : [];
  if (!content || !Object.keys(content).length) return ['body is not in the document'];
  if (!described) return ['body as ' + type + ' is not in the document'];
  if (body.json === undefined || !described.schema) return [];
  return differences(body.json, described.schema, document).map(({ path, text }) => path + ' ' + text);
}

function requestDifferences({ request }, operation, document) {
  const headers = Object.entries(request.headers).filter(([name]) => !commonHeaders.has(name));
  const places = { path: Object.entries(operation.values), query: [...new URLSearchParams(request.query ?? '')], header: headers };
  const found = Object.entries(places).flatMap(([place, given]) => parameterDifferences(given, place, operation, document));
  const described = follow(document, operation.operation.requestBody);
  const saysNothing = !request.body || JSON.stringify(request.body.json) === '{}';
  const isLeftOut = saysNothing && !described?.required;
  if (isLeftOut) return found;
  const type = mediaType(request.headers['content-type']);
  return [...found, ...bodyDifferences(request.body, type, described?.content, document)];
}

function answerDifferences({ answer }, { operation }, document) {
  const { responses = {} } = operation;
  const described = responses[answer.status] ?? responses[String(answer.status)[0] + 'XX'] ?? responses.default;
  if (!described) return ['is not in the document'];
  return bodyDifferences(answer.body, mediaType(answer.headers['content-type']), follow(document, described).content, document);
}

// A request the old API refused can be wrong in any way, so only its answer is compared.
function exchangeDifferences(exchange, operation, document) {
  const { status } = exchange.answer;
  const asked = status < 400 ? requestDifferences(exchange, operation, document) : [];
  const answered = answerDifferences(exchange, operation, document);
  return [...asked.map((text) => 'request ' + text), ...answered.map((text) => 'answer ' + status + ' ' + text)];
}

async function readExamples(root) {
  const folder = join(root, examplesFolder);
  const files = (await readdir(folder)).filter((name) => name.endsWith('.jsonl')).sort();
  const read = files.map(async (file) => {
    const lines = (await readFile(join(folder, file), 'utf8')).split('\n').filter(Boolean);
    return lines.map((line) => ({ file, ...JSON.parse(line) }));
  });
  return (await Promise.all(read)).flat();
}

// The rows of the ledger in the form of a document, so a request finds its row as it finds its operation.
function ledgerDocument(rows) {
  const paths = {};
  for (const row of rows) paths[row.path] = { ...paths[row.path], [row.method.toLowerCase()]: { row } };
  return { paths };
}

// A browser asks first whether it may call, and some tests ask for what the old API does not have. Both are no operation.
function isNoOperation({ request, answer }) {
  const isRefusedAddress = answer.status === 404 && answer.body?.json?.message?.startsWith('Cannot ' + request.method + ' ');
  return request.method === 'OPTIONS' || isRefusedAddress;
}

const readJson = async (file) => (existsSync(file) ? JSON.parse(await readFile(file, 'utf8')) : undefined);

export async function compareRecorded({ root, documentFile = join(root, apiDocument) }) {
  const rows = await readCsv(join(root, 'port/operations.csv'));
  const document = (await readJson(documentFile)) ?? { paths: {} };
  const ledger = ledgerDocument(rows);
  const operations = new Map(rows.map((row) => [operationName(row), { row, examples: 0, isThere: true, differences: new Map() }]));
  const strangers = new Set();
  for (const [name, { row }] of operations) operations.get(name).isThere = Boolean(operationOfTemplate(document, row.method, row.path));
  for (const exchange of await readExamples(root)) {
    const { method, path } = exchange.request;
    const { row } = operationOfRequest(ledger, method, path)?.operation ?? {};
    if (!row && !isNoOperation(exchange)) strangers.add(method + ' ' + path + ' in ' + exchange.file);
    if (!row) continue;
    const operation = operations.get(operationName(row));
    operation.examples += 1;
    const described = operationOfRequest(document, method, path);
    if (!operation.isThere || !described) continue;
    for (const text of exchangeDifferences(exchange, described, document)) {
      const { count = 0, file = exchange.file, test = exchange.test } = operation.differences.get(text) ?? {};
      operation.differences.set(text, { count: count + 1, file, test });
    }
  }
  return { operations, strangers: [...strangers] };
}

async function takeAgreed(root, operations) {
  const file = join(root, changesFile);
  const agreed = existsSync(file) ? await readCsv(file) : [];
  const problems = [];
  for (const { operation: name, difference, why } of agreed) {
    const operation = operations.get(name);
    const isExplained = why.trim().split(/\s+/).length >= shortestSentence;
    if (!isExplained) problems.push(changesFile + ': ' + name + ' says nowhere why it has "' + difference + '"');
    if (!operation) problems.push(changesFile + ': no operation is called ' + name);
    else if (operation.isThere && !operation.differences.delete(difference)) {
      problems.push(changesFile + ': ' + name + ' does not have "' + difference + '" any more');
    }
  }
  return problems;
}

const examplesOf = (count) => (count === 1 ? '1 example' : count + ' examples');

function linesOf(name, { isThere, examples, differences: found }) {
  if (!isThere) return [name + ': is not in the document (' + examplesOf(examples) + ')'];
  return [...found].map(([text, { count, file, test }]) =>
    name + ': ' + text + ' (' + examplesOf(count) + ', the first in ' + file + ', "' + test + '")');
}

// `problems` fail the check. `open` is what the operations that are not ported yet still differ in.
export async function checkRecorded({ root, documentFile }) {
  const { operations, strangers } = await compareRecorded({ root, documentFile });
  const problems = [...strangers.map((name) => 'port/operations.csv has no row for ' + name), ...(await takeAgreed(root, operations))];
  const open = [];
  for (const [name, operation] of operations) {
    const { row, isThere } = operation;
    const isReplacedElsewhere = row.status === 'replaced' && !isThere;
    if (row.status === 'not needed' || isReplacedElsewhere) continue;
    const lines = linesOf(name, operation);
    if (row.status === 'open') open.push(...lines.map((line) => ({ owner: row.owner, line })));
    else problems.push(...lines);
  }
  return { problems, open };
}

const { isCommand, isSelfTest } = startedAs(import.meta.url, 'recorded answers');
if (isCommand && !isSelfTest) {
  const { values } = parseArgs({ options: { owner: { type: 'string' }, document: { type: 'string' }, root: { type: 'string', default: '.' } } });
  const documentFile = values.document && resolve(values.document);
  const { problems, open } = await checkRecorded({ root: resolve(values.root), documentFile });
  const shown = open.filter(({ owner }) => values.owner === 'all' || values.owner === owner);
  for (const { owner, line } of shown) console.info(owner + ' ' + line);
  for (const problem of problems) console.error(problem);
  console.info('recorded answers: ' + open.length + ' differences in operations that are open');
  console.info('recorded answers: ' + (problems.length ? problems.length + ' differences that fail' : 'no ported operation differs'));
  process.exitCode = problems.length ? 1 : 0;
}
