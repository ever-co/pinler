#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Keeps the agent tools of the old server as agents know them, over the API document of the server.
//
//   node tools/check-tool-contract.mjs [folder]     checks the repository, or the given folder
//   node tools/check-tool-contract.mjs --self-test  runs tools/check-tool-contract.test.mjs: a planted failure per rule
//
// 1. Every operation has a tool note or an exemption, and an exemption stands in contracts/tools/exemptions.json with the
//    same reason.
// 2. Every recorded tool (contracts/tools/schemas) is a tool of the document or stands in `to_come` of
//    contracts/tools/names.json. `to_come` only shrinks: it is compared with the commit where this branch left
//    origin/develop, as the floor of the tests is.
// 3. A recorded tool sits on its recorded operation, with the recorded description and marks.
// 4. A recorded entry changes only by additions, compared with the same commit. A new description is shown.
// 5. A recorded tool takes what the record takes and sends what the record sent: tools/tool-report.mjs finds no difference
//    its note leaves unexplained.
import { execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { repository } from './lib/guard.mjs';
import { startedAs } from './lib/self-test.mjs';
import { differences, normalForm, wholeInput } from './tool-diff.mjs';
import { readRecord, toolReport } from './tool-report.mjs';

const namesFile = 'contracts/tools/names.json';
const exemptionsFile = 'contracts/tools/exemptions.json';
const entriesFolder = 'contracts/tools/schemas';
const methods = new Set(['get', 'post', 'put', 'patch', 'delete']);
// The names of the marks in a note and in the protocol.
const markNames = { read_only: 'readOnlyHint', destructive: 'destructiveHint', idempotent: 'idempotentHint', open_world: 'openWorldHint' };
const lowerBounds = new Set(['minimum', 'exclusiveMinimum', 'minLength', 'minItems', 'minProperties']);
const upperBounds = new Set(['maximum', 'exclusiveMaximum', 'maxLength', 'maxItems', 'maxProperties']);

const same = (left, right) => JSON.stringify(left) === JSON.stringify(right);
const shown = (value) => JSON.stringify(value);
const inOrder = (marks) => Object.entries(marks ?? {}).sort(([left], [right]) => (left < right ? -1 : 1));
const sameMarks = (left, right) => same(inOrder(left), inOrder(right));
const readJson = async (file, fallback) => (existsSync(file) ? JSON.parse(await readFile(file, 'utf8')) : fallback);

// The marks of a note without marks come from the method, as the server gives them.
function hintsOfMethod(method) {
  if (method === 'get') return { read_only: true };
  if (method === 'delete') return { read_only: false, destructive: true };
  return { read_only: false };
}

function marksOf(note, method) {
  const hints = note.hints ?? hintsOfMethod(method);
  const given = Object.entries(markNames).filter(([hint]) => hints[hint] !== undefined);
  return Object.fromEntries(given.map(([hint, mark]) => [mark, hints[hint]]));
}

// The text of a note without one is what the operation says about itself, as the server gives it.
function textOf(note, operation) {
  if (note.description !== undefined) return note.description;
  const texts = [operation.summary, operation.description].filter(Boolean).map((text) => text.trim());
  return texts.filter((text) => text !== '').join(' ');
}

function operationsOf(document) {
  const found = [];
  for (const [path, item] of Object.entries(document.paths ?? {})) {
    for (const [method, operation] of Object.entries(item)) {
      if (!methods.has(method)) continue;
      const name = method.toUpperCase() + ' ' + path + ' (' + (operation.operationId ?? 'no id') + ')';
      found.push({ method, name, id: operation.operationId, operation, policy: operation['x-pinler-tool'] });
    }
  }
  return found;
}

function policyProblems(operations, exemptions) {
  const problems = [];
  for (const { name, id, policy } of operations) {
    if (!policy) problems.push(name + ' has neither a tool note nor an exemption');
    else if (policy.exempt) {
      const reason = exemptions[id];
      if (reason === undefined) problems.push(name + ' is exempt, and ' + exemptionsFile + ' does not name it');
      else if (reason !== policy.exempt.reason) problems.push(name + ' is exempt for another reason than ' + exemptionsFile + ' gives: ' + shown(reason));
    } else if (!policy.name) problems.push(name + ' has a tool note without a name');
  }
  return problems;
}

// A tool of code alone stands in the document apart, as its note with its input. It has no operation and no method, so
// its marks are its own hints only.
const loneOf = (document) =>
  (document['x-pinler-lone-tools'] ?? []).map((note) => ({ name: note.name + ' (code alone)', id: null, operation: {}, policy: { ...note, hints: note.hints ?? {} } }));

function toolsOf(operations) {
  const tools = new Map();
  const problems = [];
  for (const operation of operations) {
    const name = operation.policy?.name;
    if (!name) continue;
    if (tools.has(name)) problems.push(name + ' is the tool of two operations: ' + tools.get(name).name + ' and ' + operation.name);
    else tools.set(name, operation);
  }
  return { tools, problems };
}

function nameProblems(entries, tools, toCome, before) {
  const waiting = new Set(toCome);
  const problems = [];
  for (const name of entries.keys()) {
    if (!tools.has(name) && !waiting.has(name)) problems.push(name + ' is recorded, is no tool of the API document and is not in `to_come`');
  }
  if (!before) return problems;
  // On the first release the base predates both lists. Only recorded names can seed the inventory.
  const earlier = new Set(before.toCome === null ? entries.keys() : before.toCome);
  for (const name of toCome) {
    if (!earlier.has(name)) problems.push(name + ' was added to `to_come` of ' + namesFile + ', a list that only shrinks');
  }
  return problems;
}

function recordProblems(entries, tools, operations) {
  const problems = [];
  const byOperation = new Map([...entries.values()].filter(({ operationId }) => operationId).map((entry) => [entry.operationId, entry]));
  for (const { name, id, policy } of operations) {
    const entry = byOperation.get(id);
    const isOther = entry && policy?.name !== entry.name;
    if (isOther) problems.push(name + ' is the operation of ' + entry.name + ' in the record, and its note does not name that tool');
  }
  for (const [name, { method, id, operation, policy }] of tools) {
    const entry = entries.get(name);
    if (!entry) continue;
    if (entry.operationId !== id) problems.push(name + ' is recorded on ' + entry.operationId + ', the document has it on ' + id);
    const text = textOf(policy, operation);
    if (text !== entry.description) problems.push(name + ' tells agents ' + shown(text) + ', the record ' + shown(entry.description));
    const marks = marksOf(policy, method);
    if (!sameMarks(marks, entry.annotations)) problems.push(name + ' has the marks ' + shown(marks) + ', the record ' + shown(entry.annotations));
  }
  return problems;
}

// The place `tools/tool-diff.mjs` names, in its normal form. `*` stands for the values or the names of free members, a
// name in quotes for a member whose name holds a sign of the paths.
function nodeAt(normal, path) {
  if (path === wholeInput) return normal;
  let node = normal;
  for (const step of path.match(/"(?:[^"\\]|\\.)*"|\[\]|\(\d+\)|\*|[^.[\]()*"]+/g)) {
    if (step.startsWith('"')) node = node?.properties?.[JSON.parse(step)];
    else if (step === '[]') node = node?.items;
    else if (step === '*') node = node?.additionalProperties ?? node?.propertyNames;
    else if (step.startsWith('(')) node = node?.anyOf?.[Number(step.slice(1, -1)) - 1];
    else node = node?.properties?.[step];
  }
  return node;
}

// More shapes are an addition when every shape of before is still there as it was.
function keepsShapes(was, is, path) {
  const [before, now] = [nodeAt(normalForm(was), path)?.anyOf ?? [], nodeAt(normalForm(is), path)?.anyOf ?? []];
  return before.every((shape) => now.some((other) => differences(shape, other).length === 0));
}

const isAbsent = (value) => value === undefined;

// Whether a difference only widens what an agent may send or what the schema says to it.
function widens({ path, rule, was, is }, schemas) {
  if (rule === 'description') return true;
  if (rule === 'name') return isAbsent(was);
  if (rule === 'required') return (is ?? []).every((name) => (was ?? []).includes(name));
  if (rule === 'enum') return !isAbsent(was) && (isAbsent(is) || was.every((word) => is.includes(word)));
  if (rule === 'nullable') return is === true;
  // Shapes where there were none add their rules to what stood there, so they only narrow.
  if (rule === 'shapes') return was > 0 && is > was && keepsShapes(schemas.was, schemas.is, path);
  if (lowerBounds.has(rule)) return isAbsent(is) || (!isAbsent(was) && is <= was);
  if (upperBounds.has(rule)) return isAbsent(is) || (!isAbsent(was) && is >= was);
  if (rule === 'type' || rule === 'default') return false;
  return isAbsent(is);
}

function entryChanges(name, was, is) {
  const problems = [];
  const notes = [];
  const members = new Set([...Object.keys(was), ...Object.keys(is)]);
  for (const member of ['description', 'inputSchema']) members.delete(member);
  for (const member of members) {
    const isMarks = member === 'annotations';
    const isSame = isMarks ? sameMarks(was[member], is[member]) : same(was[member], is[member]);
    if (!isSame) problems.push(name + ': `' + member + '` was ' + shown(was[member]) + ' and is ' + shown(is[member]));
  }
  if (was.description !== is.description) notes.push(name + ' tells agents something new: ' + shown(is.description) + ', before ' + shown(was.description));
  const schemas = { was: was.inputSchema, is: is.inputSchema };
  for (const found of differences(schemas.was, schemas.is)) {
    const line = name + ', ' + found.path + ', ' + found.rule + ': ' + shown(found.was) + ' -> ' + shown(found.is);
    if (!widens(found, schemas)) problems.push(line + ' takes away from what an agent could send');
    else if (found.rule === 'description') notes.push(line);
  }
  return { problems, notes };
}

function changeProblems(entries, before) {
  const problems = [];
  const notes = [];
  if (!before) return { problems, notes };
  for (const [name, was] of before.entries) {
    const is = entries.get(name);
    if (!is) {
      problems.push(entriesFolder + '/' + name + '.json was taken away; a recorded tool stays');
      continue;
    }
    const found = entryChanges(name, was, is);
    problems.push(...found.problems);
    notes.push(...found.notes);
  }
  return { problems, notes };
}

// Splits the output of `git cat-file --batch`: a line `<id> <type> <size>`, the bytes, a line end.
function batchObjects(output) {
  const objects = [];
  let at = 0;
  while (at < output.length) {
    const end = output.indexOf(10, at);
    const [, type, size] = output.subarray(at, end).toString('utf8').split(' ');
    const start = end + 1;
    objects.push(type === 'missing' ? undefined : output.subarray(start, start + Number(size)).toString('utf8'));
    at = type === 'missing' ? start : start + Number(size) + 1;
  }
  return objects;
}

/** The names to come and the entries where this branch left origin/develop. Undefined when Git cannot say. */
export function startingPoint(root) {
  const git = (options, input) => execFileSync('git', options, { cwd: root, input, maxBuffer: 256 * 1024 * 1024, stdio: ['pipe', 'pipe', 'ignore'] });
  let start;
  try {
    start = git(['merge-base', 'HEAD', 'origin/develop']).toString('utf8').trim();
  } catch {
    return undefined;
  }
  const paths = git(['ls-tree', '-r', '--name-only', start, '--', namesFile, entriesFolder]).toString('utf8').split('\n').filter(Boolean);
  if (paths.length === 0) return { start, toCome: null, entries: new Map() };
  const files = batchObjects(git(['cat-file', '--batch'], paths.map((path) => start + ':' + path).join('\n') + '\n'));
  const texts = new Map(paths.map((path, at) => [path, files[at]]));
  const names = texts.has(namesFile) ? JSON.parse(texts.get(namesFile)) : { to_come: [] };
  const entries = [...texts].filter(([path]) => path !== namesFile).map(([, text]) => JSON.parse(text));
  return { start, toCome: names.to_come ?? [], entries: new Map(entries.map((entry) => [entry.name, entry])) };
}

/**
 * `before` holds `toCome` and `entries` where the branch started; without it Git is asked. `problems` fail the check,
 * `notes` are shown.
 */
export async function checkToolContract({ root = repository, before = startingPoint(root) } = {}) {
  const { document, entries, calls } = await readRecord(root);
  const { to_come: toCome = [] } = await readJson(join(root, namesFile), {});
  const exemptions = await readJson(join(root, exemptionsFile), {});
  const operations = operationsOf(document);
  const { tools, problems: twice } = toolsOf([...operations, ...loneOf(document)]);
  const changes = changeProblems(entries, before);
  const report = toolReport({ document, entries, calls });
  const problems = [...policyProblems(operations, exemptions), ...twice, ...nameProblems(entries, tools, toCome, before),
    ...recordProblems(entries, tools, operations), ...changes.problems, ...report.problems];
  if (!before) problems.push('origin/develop is not known here, so nothing can be compared with it: git fetch origin develop');
  const recorded = [...entries.keys()].filter((name) => tools.has(name)).length;
  const exempt = operations.filter(({ policy }) => policy?.exempt).length;
  const explained = report.tools.flatMap(({ schema }) => schema.lines).filter(({ kind }) => kind === 'explained').length;
  // The log of every run shows which commit stood for develop.
  const summary = operations.length + ' operations, ' + tools.size + ' tools, ' + exempt + ' exempt; ' + recorded + ' of ' + entries.size
    + ' recorded tools are there, ' + toCome.length + ' to come; ' + explained + ' differences of inputs explained; compared with '
    + (before?.start ?? 'nothing');
  return { problems, notes: changes.notes, summary };
}

const { isCommand, isSelfTest } = startedAs(import.meta.url, 'tool contract');
if (isCommand && !isSelfTest) {
  const [folder] = process.argv.slice(2);
  const { problems, notes, summary } = await checkToolContract({ root: folder ? resolve(folder) : repository });
  for (const note of notes) console.info('tool contract: ' + note);
  for (const problem of problems) console.error('tool contract: ' + problem);
  if (problems.length === 0) console.info('tool contract: ' + summary);
  process.exitCode = problems.length === 0 ? 0 : 1;
}
