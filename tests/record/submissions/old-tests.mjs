// SPDX-License-Identifier: Apache-2.0
// Runs an old test file of submissions and writes down every question it asked the old functions, with the answer and
// the name of the test. The test file and the old functions stay as they are on disk: the test is loaded with a mark in
// its address, and only its own imports of the old code are handed a recording copy.
import { readFile } from 'node:fs/promises';
import { registerHooks } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, relative } from 'node:path';
import { pathToFileURL } from 'node:url';
import { plain, statusOf } from './book.mjs';

const mark = 'g29-recorded';
const wrappers = new Map();
const asModule = (source) => 'data:text/javascript,' + encodeURIComponent(source);
const collector = asModule([
  'export function test(name, options, run) {',
  '  globalThis.g29Tests.push({ name, run: typeof options === "function" ? options : run });',
  '}',
  'export default test;',
].join('\n'));
let installed = false;
let runs = 0;

function install() {
  if (installed) return;
  installed = true;
  registerHooks({
    resolve(specifier, context, next) {
      const fromRecordedTest = context.parentURL?.includes(mark);
      if (!fromRecordedTest) return next(specifier, context);
      if (specifier === 'node:test') return { url: collector, shortCircuit: true };
      const resolved = next(specifier, context);
      const wrapper = wrappers.get(resolved.url);
      if (wrapper) return { url: wrapper, shortCircuit: true };
      return resolved;
    },
  });
}

const isClass = (value) => typeof value === 'function' && /^class\b/.test(Function.prototype.toString.call(value));

// A copy of an old module whose functions write down each call. Classes and values pass unchanged; a schema object of
// zod is asked through `parse` and `safeParse`, which are written down as one question.
async function wrapperOf(url, module) {
  const real = await import(url);
  const where = JSON.stringify(module);
  const lines = [
    'import * as real from ' + JSON.stringify(url) + ';',
    'const record = (name, input, act) => globalThis.g29Record(' + where + ', name, input, act);',
    'const schema = (name, value, throws) => globalThis.g29Record.schema(' + where + ', name, real[name], value, throws);',
  ];
  for (const [name, value] of Object.entries(real)) {
    const named = JSON.stringify(name);
    const isSchema = value && typeof value === 'object' && typeof value.safeParse === 'function';
    if (isSchema) {
      lines.push('export const ' + name + ' = { safeParse: (value) => schema(' + named + ', value, false), '
        + 'parse: (value) => schema(' + named + ', value, true) };');
    } else if (typeof value === 'function' && !isClass(value)) {
      lines.push('export function ' + name + '(...input) { return record(' + named + ', input, () => real.' + name + '(...input)); }');
    } else {
      lines.push('export const ' + name + ' = real.' + name + ';');
    }
  }
  return asModule(lines.join('\n'));
}

function holdsFunction(value) {
  if (typeof value === 'function') return true;
  if (!value || typeof value !== 'object') return false;
  if (value instanceof Date) return false;
  return Object.values(value).some(holdsFunction);
}

// The folders a test makes for itself get a new name on every run, so they stand as numbered marks.
function marked(value, folders) {
  if (value === undefined) return undefined;
  let text = JSON.stringify(value);
  for (const [folder, name] of folders) text = text.replaceAll(JSON.stringify(folder).slice(1, -1), name);
  return JSON.parse(text.replace(/(<temporary folder \d+>)\\\\/g, '$1/'));
}

// The folders a test made, as they appear in its calls.
function madeFolders(calls) {
  const text = JSON.stringify(calls);
  const temp = JSON.stringify(tmpdir()).slice(1, -1).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const found = text.matchAll(new RegExp(temp + '(?:\\\\\\\\|/)[A-Za-z0-9_-]+', 'g'));
  const folders = [...new Set([...found].map((match) => JSON.parse('"' + match[0] + '"')))];
  return folders.map((folder, index) => [folder, '<temporary folder ' + (index + 1) + '>']);
}

export function schemaAnswer(result) {
  if (result.success) return { success: true, data: result.data };
  const issues = result.error.issues.map((issue) => ({ path: issue.path, code: issue.code, message: issue.message }));
  return { success: false, issues };
}

function recorder(calls) {
  const keep = (call) => {
    calls.push(call);
    return call;
  };
  const record = (module, name, input, act) => {
    if (holdsFunction(input)) return act();
    const call = keep({ module, function: name, input: plain(input) });
    const settle = (output) => {
      call.output = plain(output) ?? null;
      return output;
    };
    const fail = (error) => {
      call.error = error.message;
      const status = statusOf(error);
      if (status !== undefined) call.status = status;
      throw error;
    };
    try {
      const output = act();
      if (output && typeof output.then === 'function') return output.then(settle, fail);
      return settle(output);
    } catch (error) {
      return fail(error);
    }
  };
  record.schema = (module, name, schema, value, throws) => {
    const result = schema.safeParse(value);
    keep({ module, function: name, input: plain([value]), output: schemaAnswer(result) });
    if (!throws) return result;
    if (!result.success) throw result.error;
    return result.data;
  };
  record.finish = () => {
    const folders = madeFolders(calls);
    return calls.map((call) => marked(call, folders));
  };
  return record;
}

// Every test of the file with the calls it made, in the order of the file. A test that fails on the old code stops the run.
export async function recordOldTest(oldCode, testFile) {
  install();
  const path = join(oldCode, testFile);
  const source = await readFile(path, 'utf8');
  const imported = [...source.matchAll(/from '(\.\.?\/[^']+)'/g)].map((match) => match[1]);
  for (const specifier of imported) {
    const file = join(dirname(path), specifier);
    const url = pathToFileURL(file).href;
    const module = relative(oldCode, file).replaceAll('\\', '/');
    if (!wrappers.has(url)) wrappers.set(url, await wrapperOf(url, module));
  }
  globalThis.g29Tests = [];
  runs += 1;
  // Calls the file makes while it loads are kept as its set-up.
  globalThis.g29Record = recorder([]);
  await import(pathToFileURL(path).href + '?' + mark + '=' + runs);
  const tests = [];
  const setUp = globalThis.g29Record.finish();
  if (setUp.length) tests.push({ name: 'set-up of the file', calls: setUp });
  for (const { name, run } of globalThis.g29Tests) {
    globalThis.g29Record = recorder([]);
    const after = [];
    await run({ after: (done) => after.push(done) });
    for (const done of after) await done();
    tests.push({ name, calls: globalThis.g29Record.finish() });
  }
  return tests;
}
