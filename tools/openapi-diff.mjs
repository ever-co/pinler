#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Compares the document of the new API with the one of the old API, operation by operation.
//
//   node tools/openapi-diff.mjs                  fails when an operation that is ported differs
//   node tools/openapi-diff.mjs --owner 026      shows also what the open operations of one part still miss
//   node tools/openapi-diff.mjs --owner all      the same for every part
//   node tools/openapi-diff.mjs --self-test      planted differences; each one has to be found
//
// Options: --document <file> for another document, --root <folder> for another repository.
//
// It reports everything a client of the old API could miss: an operation, a way to sign in, a parameter, a field, a
// default, a limit, a listed value, an answer. What is only new is no difference. A difference that is wanted has a row
// in contracts/openapi/changes.csv with the operation, the difference as this command prints it and a sentence saying why.
//
// The common members of a refusal are not compared: every operation answers one with the same problem document.
import { existsSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { operationOfTemplate, resolve as follow } from './api-document.mjs';
import { readCsv } from './csv.mjs';
import { startedAs } from './lib/self-test.mjs';
import { shapeDifferences, shapeOf } from './lib/schema-shape.mjs';

const oldDocument = 'contracts/openapi/old.json';
const newDocument = 'contracts/openapi/pinler-api.v1.json';
const changesFile = 'contracts/openapi/changes.csv';
const shortestSentence = 3;
// What the ways in of the old document are called now.
const waysIn = {
  tenantBearer: 'tenantBearer',
  browserSession: 'browserCookie',
  browserCookie: 'browserCookie',
  agencyShareBearer: 'linkBearer',
  submissionReportShareBearer: 'linkBearer',
};
const inEveryRefusal = new Set(['statusCode', 'message', 'error', 'code', 'errors']);

const operationName = ({ method, path }) => method + ' ' + path;

function waysInto(document, { operation }) {
  const ways = operation.security ?? document.security ?? [];
  return { names: new Set(ways.flatMap((way) => Object.keys(way))), isOpen: !ways.length || ways.some((way) => !Object.keys(way).length) };
}

function credentialDifferences(old, now) {
  const [was, is] = [waysInto(old.document, old), waysInto(now.document, now)];
  const wanted = new Set([...was.names].map((name) => waysIn[name] ?? name));
  const found = [...wanted].filter((name) => !is.names.has(name)).map((name) => 'does not take ' + name);
  if (was.isOpen && !is.isOpen) found.push('needs a credential now');
  if (!was.isOpen && is.isOpen) found.push('can be called without a credential');
  return found;
}

// The values of an address are known by their place in it, since they can be called differently.
function parametersOf({ template, parameters, document }) {
  const places = template.match(/\{[^}]+\}/g) ?? [];
  return new Map(parameters.map((parameter) => {
    const { name, in: place } = parameter;
    const key = { path: 'value ' + (places.indexOf('{' + name + '}') + 1), header: name.toLowerCase() }[place] ?? name;
    return [place + ' ' + key, { ...parameter, shape: shapeOf(parameter.schema, document) }];
  }));
}

function parameterDifferences(old, now) {
  const [was, is] = [parametersOf(old), parametersOf(now)];
  const found = [];
  for (const [name, { required, shape }] of was) {
    const parameter = is.get(name);
    if (!parameter) {
      found.push(name + ' is missing');
      continue;
    }
    if (required && !parameter.required) found.push(name + ' can be left out now');
    if (!required && parameter.required) found.push(name + ' is required now');
    found.push(...shapeDifferences(shape, parameter.shape, true).map((text) => name + ' ' + text));
  }
  const added = [...is].filter(([name, { required }]) => required && !was.has(name));
  return [...found, ...added.map(([name]) => name + ' is new and required')];
}

function contentDifferences(was, is, old, now, isAsked) {
  return Object.entries(was?.content ?? {}).flatMap(([type, { schema }]) => {
    const described = is?.content?.[type];
    if (!described) return ['as ' + type + ' is missing'];
    return shapeDifferences(shapeOf(schema, old.document), shapeOf(described.schema, now.document), isAsked);
  });
}

function bodyDifferences(old, now) {
  const was = follow(old.document, old.operation.requestBody);
  const is = follow(now.document, now.operation.requestBody);
  const found = contentDifferences(was, is, old, now, true);
  if (was && is && was.required && !is.required) found.push('can be left out now');
  if (is?.required && !was?.required) found.push('is required now');
  return found.map((text) => 'body ' + text);
}

// A refusal has one form for the whole API. Only what this one says beyond it is compared, whatever its media type.
function refusalDifferences(was, is, old, now) {
  const schemaOf = (answer, document) => shapeOf(Object.values(answer.content ?? {})[0]?.schema, document);
  const said = schemaOf(was, old.document);
  const more = [...said.fields].filter(([name]) => !inEveryRefusal.has(name));
  const own = { ...shapeOf({}, old.document), fields: new Map(more) };
  return shapeDifferences(own, schemaOf(is, now.document), false);
}

function answerDifferences(old, now) {
  const { responses = {} } = now.operation;
  return Object.entries(old.operation.responses ?? {}).flatMap(([status, response]) => {
    const isRefusal = Number(status) >= 400;
    const answer = responses[status] ?? (isRefusal ? responses[status[0] + 'XX'] ?? responses.default : undefined);
    if (!answer) return ['answer ' + status + ' is missing'];
    const [was, is] = [follow(old.document, response), follow(now.document, answer)];
    const found = isRefusal ? refusalDifferences(was, is, old, now) : contentDifferences(was, is, old, now, false);
    const headers = new Set(Object.keys(is.headers ?? {}).map((name) => name.toLowerCase()));
    const lost = Object.keys(was.headers ?? {}).filter((name) => !headers.has(name.toLowerCase()));
    return [...found, ...lost.map((name) => 'header ' + name + ' is missing')].map((text) => 'answer ' + status + ' ' + text);
  });
}

function operationDifferences(old, now) {
  const [was, is] = [old.operation.operationId, now.operation.operationId];
  const renamed = was === is ? [] : ['is called ' + is + ' instead of ' + was];
  return [...renamed, ...credentialDifferences(old, now), ...parameterDifferences(old, now), ...bodyDifferences(old, now),
    ...answerDifferences(old, now)];
}

const readJson = async (file) => JSON.parse(await readFile(file, 'utf8'));
// The new document is written with the first operation.
const readNew = async (file) => (existsSync(file) ? readJson(file) : { paths: {} });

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

function compared(row, old, now) {
  const [was, is] = [old, now].map((document) => {
    const found = operationOfTemplate(document, row.method, row.path);
    return found && { ...found, document };
  });
  if (!was) return { row, isKnown: false, isThere: Boolean(is), differences: new Set() };
  const differences = is ? operationDifferences(was, is) : ['is not in the document'];
  return { row, isKnown: true, isThere: Boolean(is), differences: new Set(differences) };
}

// `problems` fail the check. `open` is what the operations that are not ported yet still differ in.
export async function compareDocuments({ root, documentFile = join(root, newDocument) }) {
  const rows = await readCsv(join(root, 'port/operations.csv'));
  const [old, now] = await Promise.all([readJson(join(root, oldDocument)), readNew(documentFile)]);
  const operations = new Map(rows.map((row) => [operationName(row), compared(row, old, now)]));
  const problems = await takeAgreed(root, operations);
  const open = [];
  for (const [name, { row, isKnown, isThere, differences }] of operations) {
    if (!isKnown) problems.push(oldDocument + ' does not have ' + name);
    const isReplacedElsewhere = row.status === 'replaced' && !isThere;
    if (row.status === 'not needed' || isReplacedElsewhere) continue;
    const lines = [...differences].map((text) => name + ': ' + text);
    if (row.status === 'open') open.push(...lines.map((line) => ({ owner: row.owner, line })));
    else problems.push(...lines);
  }
  return { problems, open };
}

const { isCommand, isSelfTest } = startedAs(import.meta.url, 'openapi diff');
if (isCommand && !isSelfTest) {
  const { values } = parseArgs({ options: { owner: { type: 'string' }, document: { type: 'string' }, root: { type: 'string', default: '.' } } });
  const documentFile = values.document && resolve(values.document);
  const { problems, open } = await compareDocuments({ root: resolve(values.root), documentFile });
  const shown = open.filter(({ owner }) => values.owner === 'all' || values.owner === owner);
  for (const { owner, line } of shown) console.info(owner + ' ' + line);
  for (const problem of problems) console.error(problem);
  console.info('openapi diff: ' + open.length + ' differences in operations that are open');
  console.info('openapi diff: ' + (problems.length ? problems.length + ' differences that fail' : 'no ported operation differs'));
  process.exitCode = problems.length ? 1 : 0;
}
