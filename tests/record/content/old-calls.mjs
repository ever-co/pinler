// SPDX-License-Identifier: Apache-2.0
// Runs an old unit test file as it is and writes down every call it made to the old functions it tests: the function,
// what it got, what it answered or the sentence it refused with, under the name of the test. The test still asserts
// everything it asserted, so a recording exists only when the old test passed.
//
// A function handed to an old function (such as the nofollow rule) is written as `{ "calls": [[input, answer], ...] }`
// in the order the old function asked it.
import { registerHooks } from 'node:module';
import { pathToFileURL } from 'node:url';
import { join } from 'node:path';

const marker = 'content-recorded-test';
const watched = new Map();
let current = null;

const collector = [
  'export function test(name, ...rest) { globalThis.contentOldTests.push({ name, run: rest.at(-1) }); }',
  'export const it = test;',
  'export default test;',
].join('\n');

const asModule = (source) => 'data:text/javascript,' + encodeURIComponent(source);

function wrapperOf(realUrl, names) {
  const lines = ['import * as real from ' + JSON.stringify(realUrl) + ';', 'export * from ' + JSON.stringify(realUrl) + ';',
    'const call = (...parts) => globalThis.contentOldCall(...parts);'];
  for (const name of names) {
    lines.push('export function ' + name + '(...input) { return call(' + JSON.stringify(name) + ', real.' + name + ', input); }');
  }
  return lines.join('\n');
}

registerHooks({
  resolve(specifier, context, next) {
    const parent = context.parentURL ?? '';
    const testId = parent.includes(marker) ? new URL(parent).searchParams.get(marker) : null;
    const names = testId === null ? undefined : watched.get(testId)?.[specifier];
    if (testId !== null && specifier === 'node:test') return { url: asModule(collector), shortCircuit: true };
    if (!names) return next(specifier, context);
    const real = next(specifier, context);
    return { url: asModule(wrapperOf(real.url, names)), shortCircuit: true };
  },
});

const snapshot = (value) => (value === undefined ? undefined : JSON.parse(JSON.stringify(value)));

// Gives the old function the same values, with every handed-over function replaced by one that writes its calls down.
function instrumented(value, seen) {
  if (typeof value === 'function') {
    const calls = [];
    seen.push(calls);
    const wrapper = (...input) => {
      const answer = value(...input);
      calls.push([snapshot(input), snapshot(answer)]);
      return answer;
    };
    return { value: wrapper, describe: () => ({ calls }) };
  }
  const plain = value !== null && typeof value === 'object' && (Array.isArray(value) || Object.getPrototypeOf(value) === Object.prototype);
  if (!plain) return { value, describe: () => snapshot(value) };
  const parts = Object.entries(value).map(([key, part]) => [key, instrumented(part, seen)]);
  const copy = Array.isArray(value) ? parts.map(([, part]) => part.value) : Object.fromEntries(parts.map(([key, part]) => [key, part.value]));
  const describe = () => {
    if (Array.isArray(value)) return parts.map(([, part]) => part.describe());
    return Object.fromEntries(parts.map(([key, part]) => [key, part.describe()]));
  };
  return { value: copy, describe };
}

function settle(record, output) {
  record.output = snapshot(output);
  return output;
}

globalThis.contentOldCall = (name, run, input) => {
  const record = { function: name };
  const handed = instrumented(input, []);
  current.calls.push(record);
  const finish = () => {
    record.input = handed.describe();
  };
  try {
    const output = run(...handed.value);
    if (output instanceof Promise) {
      return output.then((value) => settle(record, value), (error) => {
        record.error = error.message;
        throw error;
      }).finally(finish);
    }
    finish();
    return settle(record, output);
  } catch (error) {
    finish();
    record.error = error.message;
    throw error;
  }
};

let runs = 0;

// `imports` maps each specifier the test imports to the names of the old functions to write down.
export async function recordOldTest(oldCode, testPath, imports) {
  runs += 1;
  const id = String(runs);
  watched.set(id, imports);
  globalThis.contentOldTests = [];
  const url = pathToFileURL(join(oldCode, testPath));
  url.searchParams.set(marker, id);
  await import(url.href);
  const tests = globalThis.contentOldTests;
  const recorded = [];
  for (const { name, run } of tests) {
    current = { name, calls: [] };
    try {
      await run({ name, diagnostic() {}, skip() {}, todo() {}, mock: null });
    } catch (error) {
      throw new Error('The old test "' + name + '" of ' + testPath + ' failed while it was recorded: ' + error.message, { cause: error });
    }
    if (!current.calls.length) throw new Error('The old test "' + name + '" of ' + testPath + ' called none of the watched functions.');
    recorded.push(current);
  }
  current = null;
  if (!recorded.length) throw new Error(testPath + ' holds no test.');
  return recorded;
}

// One case per call: `input` is the function's name and what it got, so one Rust test reads the whole file.
export function callLines(recorded) {
  return recorded.flatMap(({ name, calls }) => calls.map((call) => {
    const answer = 'error' in call ? { error: call.error } : { output: call.output };
    return JSON.stringify({ name, input: [call.function, call.input], ...answer });
  }));
}
