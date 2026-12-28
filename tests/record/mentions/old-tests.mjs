// SPDX-License-Identifier: Apache-2.0
// Runs an old unit test file of mentions and writes down every question it asked the old functions, with the answer and
// the name of the test. The test file and the old functions stay as they are on disk: the test is loaded with a mark in
// its address, and only its own imports of the old code (static or `await import`) are handed a recording copy.
import { readFile } from 'node:fs/promises';
import { registerHooks } from 'node:module';
import { dirname, join, relative } from 'node:path';
import { pathToFileURL } from 'node:url';
import { holdsFunction, plain } from './book.mjs';

const mark = 'g30-recorded';
const wrappers = new Map();
const asModule = (source) => 'data:text/javascript,' + encodeURIComponent(source);
const collector = asModule([
  'export function test(name, options, run) {',
  '  globalThis.g30Tests.push({ name, run: typeof options === "function" ? options : run });',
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

// A copy of an old module whose functions write down each call. Classes and values pass unchanged.
async function wrapperOf(url, module) {
  const real = await import(url);
  const where = JSON.stringify(module);
  const lines = [
    'import * as real from ' + JSON.stringify(url) + ';',
    'const record = (name, input, act) => globalThis.g30Record(' + where + ', name, input, act);',
  ];
  for (const [name, value] of Object.entries(real)) {
    const named = JSON.stringify(name);
    if (typeof value === 'function' && !isClass(value)) {
      lines.push('export function ' + name + '(...input) { return record(' + named + ', input, () => real.' + name + '(...input)); }');
    } else {
      lines.push('export const ' + name + ' = real.' + name + ';');
    }
  }
  return asModule(lines.join('\n'));
}

function recorder(calls) {
  return (module, name, input, act) => {
    if (holdsFunction(input)) return act();
    const call = { module, function: name, input: plain(input) };
    calls.push(call);
    const settle = (output) => {
      call.output = plain(output) ?? null;
      return output;
    };
    const fail = (error) => {
      call.error = error.message;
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
}

// The modules of the old code a test file imports, by their address and their path in the old checkout.
function importsOf(source, path, oldCode) {
  const specifiers = [...source.matchAll(/(?:from |import\()'(\.\.?\/[^']+)'/g)].map((match) => match[1]);
  return [...new Set(specifiers)].map((specifier) => {
    const file = join(dirname(path), specifier);
    return { url: pathToFileURL(file).href, module: relative(oldCode, file).replaceAll('\\', '/') };
  });
}

// Every test of the file with the calls it made, in the order of the file. A test that fails on the old code stops the run.
export async function recordOldTest(oldCode, testFile) {
  install();
  const path = join(oldCode, testFile);
  const source = await readFile(path, 'utf8');
  for (const { url, module } of importsOf(source, path, oldCode)) {
    if (!wrappers.has(url)) wrappers.set(url, await wrapperOf(url, module));
  }
  globalThis.g30Tests = [];
  runs += 1;
  await import(pathToFileURL(path).href + '?' + mark + '=' + runs);
  const tests = [];
  for (const { name, run } of globalThis.g30Tests) {
    const calls = [];
    globalThis.g30Record = recorder(calls);
    await run({ after: () => {} });
    tests.push({ name, calls });
  }
  return tests;
}
