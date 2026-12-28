#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Puts every recorded tool the API document declares beside its record: the schema derived from the operation and its note,
// input by input, and the request made from each recorded input beside the request the old server sent.
//
//   node tools/tool-report.mjs                  prints the report; fails on a difference nobody explained
//   node tools/tool-report.mjs --tool <name>    the same for one tool
//
// Options: --document <file> for another document, --root <folder> for another repository.
//
// The schema is derived the way crates/module-api/src/tools.rs derives it. The server gives an agent this schema and never
// reads the record, so a difference is a place where the operation takes something else than the old tool did. It is
// explained when the note lists the input under `input.differs` with a reason, or when it is the default the note fills
// itself; explained ones are counted apart. The texts of the inputs, which few of the old tools had, are counted apart
// as well.
//
// The request is made the way the tool server makes it: members the recorded schema does not know are dropped, the texts
// the note lists are trimmed, the defaults of the schema and then of the note are filled in, and every value goes to its
// place in the order of the recorded schema, the constants last. Path values are not encoded, the query is written as
// URLSearchParams writes it, an empty query leaves no `?`, and a header value loses the spaces at its ends, as HTTP has it.
// The tool of a handler is left to the tests of the handler.
import { existsSync } from 'node:fs';
import { readFile, readdir } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { pathToFileURL } from 'node:url';
import { resolve as follow } from './api-document.mjs';
import { differences, wholeInput } from './tool-diff.mjs';

const documentFile = 'contracts/openapi/pinler-api.v1.json';
const entriesFolder = 'contracts/tools/schemas';
const callsFile = 'tests/golden/tools/requests.jsonl';
const methods = new Set(['get', 'post', 'put', 'patch', 'delete']);
const inDocument = '#/components/schemas/';
const inSchema = '#/$defs/';
const waitSeconds = 15;
const keptHeaders = ['content-type', 'idempotency-key'];

const isObject = (value) => typeof value === 'object' && value !== null && !Array.isArray(value);
const shown = (value) => JSON.stringify(value);
const sameJson = (left, right) => JSON.stringify(sortedKeys(left)) === JSON.stringify(sortedKeys(right));

function sortedKeys(value) {
  if (Array.isArray(value)) return value.map(sortedKeys);
  if (!isObject(value)) return value;
  return Object.fromEntries(Object.keys(value).sort().map((name) => [name, sortedKeys(value[name])]));
}

// Every reference into the document points into the schema itself, and the named schemas it needs come along.
function standingAlone(schema, document) {
  const named = {};
  const open = [];
  const pointInside = (value) => {
    if (Array.isArray(value)) return value.map(pointInside);
    if (!isObject(value)) return value;
    const copy = {};
    for (const [name, member] of Object.entries(value)) {
      const isReference = name === '$ref' && typeof member === 'string' && member.startsWith(inDocument);
      if (isReference) open.push(member.slice(inDocument.length));
      copy[name] = isReference ? inSchema + member.slice(inDocument.length) : pointInside(member);
    }
    return copy;
  };
  const inside = pointInside(schema);
  while (open.length > 0) {
    const name = open.pop();
    if (Object.hasOwn(named, name)) continue;
    named[name] = pointInside(document.components?.schemas?.[name] ?? {});
  }
  return Object.keys(named).length > 0 ? { ...inside, $defs: named } : inside;
}

/** The input schema an operation and its note give, and the member of the request each input fills. */
export function derivedInput(document, operation, note) {
  const map = note.input ?? {};
  const [rename, constant, defaults] = [map.rename ?? {}, map.constant ?? {}, map.default ?? {}];
  const hidden = new Set(map.hide ?? []);
  const properties = {};
  const required = [];
  const places = new Map();
  const seen = new Set();
  const problems = [];
  const complain = (member, what) => problems.push('the note of ' + note.name + ' names ' + member + ': it ' + what);
  const add = (member, name, schema, isRequired) => {
    seen.add(member);
    if (Object.hasOwn(constant, member)) return;
    if (hidden.has(member)) {
      if (isRequired && !note.handler) complain(member, 'is hidden, although the operation needs it');
      return;
    }
    const input = rename[member] ?? name;
    const value = defaults[input];
    const withDefault = value !== undefined && isObject(schema) ? { ...schema, default: value } : schema;
    if (isRequired && value === undefined) required.push(input);
    if (places.has(input)) complain(member, 'has the name of another input');
    properties[input] = withDefault;
    places.set(input, member);
  };
  for (const parameter of (operation.parameters ?? []).map((value) => follow(document, value))) {
    const place = { path: 'path.', query: 'query.', header: 'header.' }[parameter.in];
    if (!place) continue;
    const schema = { ...(parameter.schema ?? {}), ...(parameter.description && { description: parameter.description }) };
    add(place + parameter.name, parameter.name, schema, parameter.required === true);
  }
  const body = follow(document, operation.requestBody);
  const bodySchema = body?.content?.['application/json']?.schema;
  const takesBody = !['none', 'empty-object'].includes(note.body) && bodySchema !== undefined;
  if (takesBody) {
    const isNeeded = body.required !== false;
    const whole = followNamed(document, bodySchema);
    if (!isObject(whole.properties)) add('body.', 'body', bodySchema, isNeeded);
    else {
      for (const [name, schema] of Object.entries(whole.properties)) add('body.' + name, name, schema, isNeeded && (whole.required ?? []).includes(name));
    }
  }
  for (const member of [...Object.keys(rename), ...Object.keys(constant), ...hidden]) {
    if (!seen.has(member)) complain(member, 'is no value of the operation');
  }
  const schema = standingAlone({ type: 'object', properties, ...(required.length > 0 && { required }) }, document);
  return { schema, places, problems };
}

function followNamed(document, schema) {
  const reference = schema?.$ref;
  const isNamed = typeof reference === 'string' && reference.startsWith(inDocument);
  if (!isNamed) return schema;
  return followNamed(document, document.components?.schemas?.[reference.slice(inDocument.length)] ?? schema);
}

// The input of a difference of `tools/tool-diff.mjs`, and the root list of required inputs split into its names.
function byInput(found) {
  const step = /^(?:"(?:[^"\\]|\\.)*"|[^.[(*"]+)/.exec(found.path)?.[0];
  if (step?.startsWith('"')) return [{ ...found, input: JSON.parse(step) }];
  if (step) return [{ ...found, input: step }];
  const isRootList = found.path === wholeInput && found.rule === 'required';
  if (!isRootList) return [{ ...found, input: wholeInput }];
  const [was, is] = [found.was ?? [], found.is ?? []];
  const onlyRecorded = was.filter((name) => !is.includes(name)).map((input) => ({ input, path: input, rule: 'required', was: true }));
  const onlyDerived = is.filter((name) => !was.includes(name)).map((input) => ({ input, path: input, rule: 'required', is: true }));
  return [...onlyRecorded, ...onlyDerived];
}

const lineOf = ({ path, rule, was, is }) => path + ', ' + rule + ': ' + shown(was) + ' in the record, ' + shown(is) + ' from the operation';

// The note fills a value the old tool filled without a default in its schema: the note is the explanation.
function isNoteDefault({ path, input, rule, was, is }, note) {
  const filled = note.input?.default ?? {};
  const isTopLevel = path === input && Object.hasOwn(filled, input);
  return isTopLevel && rule === 'default' && was === undefined && sameJson(is, filled[input]);
}

function schemaReport(entry, derived, note) {
  const explained = note.input?.differs ?? {};
  const lines = [];
  for (const found of differences(entry.inputSchema, derived.schema).flatMap(byInput)) {
    let kind = 'unexplained';
    if (found.rule === 'description') kind = 'text';
    else if (Object.hasOwn(explained, found.input) || isNoteDefault(found, note)) kind = 'explained';
    lines.push({ input: found.input, kind, line: lineOf(found) });
  }
  const differing = new Set(lines.filter(({ kind }) => kind !== 'text').map(({ input }) => input));
  const stale = Object.keys(explained).filter((input) => !differing.has(input));
  const inputs = Object.keys(entry.inputSchema.properties ?? {});
  return { lines, stale, equal: inputs.filter((input) => !differing.has(input)).length };
}

function resolveLocal(schema, root) {
  if (!isObject(schema) || typeof schema.$ref !== 'string') return schema ?? {};
  const steps = schema.$ref.replace(/^#\//, '').split('/');
  return resolveLocal(steps.reduce((value, step) => value?.[step], root), root);
}

// The option of several an object fits best: the one that knows most of its members.
function bestOption(value, options, root) {
  const resolved = options.map((option) => resolveLocal(option, root));
  if (!isObject(value)) return resolved.find((option) => option.type !== 'object') ?? resolved[0];
  const known = (option) => Object.keys(value).filter((name) => Object.hasOwn(option.properties ?? {}, name)).length;
  return resolved.reduce((best, option) => (known(option) > known(best) ? option : best));
}

// What the tool server keeps of a value: members a closed or plain object does not know go, in the order of its schema.
function kept(value, given, root) {
  const schema = resolveLocal(given, root);
  const options = schema.anyOf ?? schema.oneOf;
  if (options) return kept(value, bestOption(value, options, root), root);
  if (Array.isArray(value)) return isObject(schema.items) ? value.map((entry) => kept(entry, schema.items, root)) : value;
  if (!isObject(value) || !isObject(schema.properties)) return value;
  const free = schema.additionalProperties;
  const isFree = free !== undefined && free !== false;
  const result = {};
  for (const name of Object.keys(schema.properties)) {
    if (value[name] !== undefined) result[name] = kept(value[name], schema.properties[name], root);
  }
  for (const [name, member] of Object.entries(value)) {
    const isOther = !Object.hasOwn(schema.properties, name);
    if (isOther && isFree) result[name] = isObject(free) ? kept(member, free, root) : member;
  }
  return result;
}

// `name` or `checks[].name`: the text, or that member of every entry.
function trimmed(value, steps) {
  if (steps.length === 0) return typeof value === 'string' ? value.trim() : value;
  const [step, ...rest] = steps;
  if (step === '[]') return Array.isArray(value) ? value.map((entry) => trimmed(entry, rest)) : value;
  if (!isObject(value) || value[step] === undefined) return value;
  return { ...value, [step]: trimmed(value[step], rest) };
}

function withDefaults(value, given, root) {
  const schema = resolveLocal(given, root);
  if (!isObject(value) || !isObject(schema.properties)) return value;
  const result = { ...value };
  for (const [name, member] of Object.entries(schema.properties)) {
    if (result[name] === undefined && member.default !== undefined) result[name] = member.default;
    else if (result[name] !== undefined) result[name] = withDefaults(result[name], member, root);
  }
  return result;
}

// The input as the tool server hands it on: dropped, trimmed, filled in.
function preparedInput(entry, note, input) {
  const served = entry.inputSchema;
  let value = kept(input, served, served);
  for (const path of note.input?.trim ?? []) value = trimmed(value, path.replaceAll('[]', '.[]').split('.').filter(Boolean));
  value = withDefaults(value, served, served);
  for (const [name, fallback] of Object.entries(note.input?.default ?? {})) {
    if (value[name] === undefined) value[name] = fallback;
  }
  return value;
}

/** The request the tool server sends for a recorded input. */
export function requestOf({ entry, note, method, path, operation, places }, input) {
  const value = preparedInput(entry, note, input);
  const order = [...Object.keys(entry.inputSchema.properties ?? {}), ...Object.keys(value)];
  const problems = [];
  const sent = [];
  for (const name of new Set(order)) {
    if (value[name] === undefined) continue;
    const member = places.get(name);
    if (member) sent.push([member, value[name]]);
    else problems.push('the input ' + name + ' has no place in the request');
  }
  sent.push(...Object.entries(note.input?.constant ?? {}));
  const pathValues = {};
  const query = new URLSearchParams();
  const headers = { 'content-type': 'application/json' };
  let members = {};
  let whole;
  for (const [member, given] of sent) {
    const [place, ...rest] = member.split('.');
    const name = rest.join('.');
    if (place === 'path') pathValues[name] = String(given);
    else if (place === 'query') query.append(name, String(given));
    else if (place === 'header') headers[name.toLowerCase()] = String(given).trim();
    else if (name === '') whole = given;
    else members = { ...members, [name]: given };
  }
  const address = path.replaceAll(/\{([^}]+)\}/g, (text, name) => pathValues[name] ?? text);
  const kind = note.body ?? (operation.requestBody ? 'members' : 'none');
  const body = { members: JSON.stringify(whole ?? members), 'empty-object': '{}', none: undefined }[kind];
  const recordedHeaders = Object.fromEntries(keptHeaders.filter((name) => headers[name] !== undefined).map((name) => [name, headers[name]]));
  const request = { method: method.toUpperCase(), path: address + (query.size > 0 ? '?' + query : ''), headers: recordedHeaders, body,
    waitSeconds: note.wait_seconds ?? waitSeconds };
  return { request, problems };
}

function requestDifferences(made, recorded) {
  const found = [];
  const recordedPath = recorded.path.replace(/\?$/, '');
  if (made.method !== recorded.method) found.push('method ' + made.method + ', the record ' + recorded.method);
  if (made.path !== recordedPath) found.push('address ' + made.path + ', the record ' + recordedPath);
  if (shown(sortedKeys(made.headers)) !== shown(sortedKeys(recorded.headers))) found.push('headers ' + shown(made.headers) + ', the record ' + shown(recorded.headers));
  if (made.waitSeconds !== recorded.waitSeconds) found.push('wait ' + made.waitSeconds + ' s, the record ' + recorded.waitSeconds + ' s');
  if (made.body === recorded.body) return found;
  const isSameValue = made.body !== undefined && recorded.body !== undefined && sameJson(JSON.parse(made.body), JSON.parse(recorded.body));
  if (isSameValue) found.push('the members of the body leave in another order: ' + made.body + ', the record ' + recorded.body);
  else found.push('body ' + (made.body ?? 'none') + ', the record ' + (recorded.body ?? 'none'));
  return found;
}

function requestReport(tool, calls) {
  if (tool.note.handler || tool.lone) return { equal: 0, lines: [], left: calls.length };
  const lines = [];
  let equal = 0;
  for (const { way, input, requests } of calls) {
    const { request, problems } = requestOf(tool, input);
    const found = [...problems, ...requestDifferences(request, requests.at(-1))];
    if (found.length === 0) equal += 1;
    lines.push(...found.map((text) => way + ': ' + text));
  }
  return { equal, lines, left: 0 };
}

function recordedTools(document, entries) {
  const tools = [];
  for (const [path, item] of Object.entries(document.paths ?? {})) {
    for (const [method, operation] of Object.entries(item)) {
      const note = operation['x-pinler-tool'];
      const entry = methods.has(method) && entries.get(note?.name);
      if (entry) tools.push({ name: note.name, entry, note, method, path, operation });
    }
  }
  // A tool of code alone has its input in its note and sends no request of the API.
  for (const note of document['x-pinler-lone-tools'] ?? []) {
    const entry = entries.get(note.name);
    if (entry) tools.push({ name: note.name, entry, note, lone: { schema: note.inputSchema, places: new Map(), problems: [] } });
  }
  return tools.sort((left, right) => (left.name < right.name ? -1 : 1));
}

/**
 * The report of every recorded tool the document declares. `problems` are the differences nobody explained, the notes that
 * cannot be read and the explanations of differences that are not there.
 */
export function toolReport({ document, entries, calls }) {
  const tools = [];
  const problems = [];
  for (const tool of recordedTools(document, entries)) {
    const derived = tool.lone ?? derivedInput(document, tool.operation, tool.note);
    const schema = schemaReport(tool.entry, derived, tool.note);
    const requests = requestReport({ ...tool, places: derived.places }, calls.filter((call) => call.tool === tool.name));
    const unexplained = schema.lines.filter(({ kind }) => kind === 'unexplained');
    problems.push(...derived.problems);
    problems.push(...unexplained.map(({ line }) => tool.name + ', input ' + line));
    problems.push(...schema.stale.map((input) => tool.name + ' explains a difference of ' + input + ' that is not there'));
    problems.push(...requests.lines.map((line) => tool.name + ', request ' + line));
    tools.push({ name: tool.name, schema, requests });
  }
  return { tools, problems };
}

/** The document, the recorded entries by name and the recorded calls of a repository. */
export async function readRecord(root, document = join(root, documentFile)) {
  const read = async (file, fallback) => (existsSync(file) ? readFile(file, 'utf8') : fallback);
  const folder = join(root, entriesFolder);
  const files = existsSync(folder) ? (await readdir(folder)).filter((file) => file.endsWith('.json')) : [];
  const entries = await Promise.all(files.map(async (file) => JSON.parse(await readFile(join(folder, file), 'utf8'))));
  const calls = (await read(join(root, callsFile), '')).split('\n').filter(Boolean).map((line) => JSON.parse(line));
  return { document: JSON.parse(await read(document, '{"paths":{}}')), entries: new Map(entries.map((entry) => [entry.name, entry])), calls };
}

const count = (lines, kind) => lines.filter((line) => line.kind === kind).length;

function printed({ name, schema, requests }) {
  const inputs = schema.equal + ' inputs equal, ' + count(schema.lines, 'explained') + ' differences explained, ' + count(schema.lines, 'unexplained')
    + ' not, ' + count(schema.lines, 'text') + ' texts';
  const calls = requests.left > 0 ? requests.left + ' calls left to its handler' : requests.equal + ' calls equal, ' + requests.lines.length + ' differences';
  const lines = [name + ': ' + inputs + '; ' + calls];
  for (const { kind, line } of schema.lines) lines.push('  ' + kind + ': ' + line);
  for (const line of requests.lines) lines.push('  request ' + line);
  return lines;
}

const isCommand = process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href;
if (isCommand) {
  const { values } = parseArgs({ options: { tool: { type: 'string' }, document: { type: 'string' }, root: { type: 'string', default: '.' } } });
  const root = resolve(values.root);
  const record = await readRecord(root, values.document && resolve(values.document));
  const { tools, problems } = toolReport(record);
  const shownTools = tools.filter(({ name }) => !values.tool || name === values.tool);
  for (const tool of shownTools) console.info(printed(tool).join('\n'));
  const all = tools.flatMap(({ schema }) => schema.lines);
  console.info('tool report: ' + tools.length + ' of ' + record.entries.size + ' recorded tools in the document; ' + count(all, 'explained')
    + ' differences of inputs explained, ' + count(all, 'unexplained') + ' not, ' + count(all, 'text') + ' texts');
  for (const problem of problems) console.error('tool report: ' + problem);
  process.exitCode = problems.length === 0 ? 0 : 1;
}
