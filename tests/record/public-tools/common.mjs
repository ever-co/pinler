// SPDX-License-Identifier: Apache-2.0
// Helpers of the golden files of the public tools: named cases, long texts written as a digest, the old tests run with
// every call of the old functions written down, and the sentences of an old file that no answer holds.
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { registerHooks } from 'node:module';
import { pathToFileURL } from 'node:url';

// A text longer than this is written as its length and digest, so a file stays readable. The Rust test makes the same
// text (the README says how) and compares the digest.
const longText = 1000;

export function sha256(text) {
  return createHash('sha256').update(text, 'utf8').digest('hex');
}

function codePointCut(text, from, to) {
  return Array.from(text).slice(from, to).join('');
}

export function shrunk(text) {
  const points = Array.from(text);
  return { length: text.length, sha256: sha256(text), starts: codePointCut(text, 0, 24), ends: points.slice(-24).join('') };
}

// A list or object whose JSON text is still longer than this after its texts were shrunk is written as the length and
// digest of that JSON text.
const longJson = 20000;

// The old code cuts texts in UTF-16 units and can leave half of a pair at the end. Its JSON answer carried that half
// as an escape such as `\ud83d`; a file in UTF-8 cannot hold the half itself, so it holds those six signs.
function wholeText(text) {
  if (text.isWellFormed()) return text;
  return text.replace(/[\ud800-\udfff]/g, (unit, offset) => {
    const code = unit.charCodeAt(0);
    const next = text.charCodeAt(offset + 1);
    const previous = text.charCodeAt(offset - 1);
    const pairsForward = code <= 0xdbff && next >= 0xdc00 && next <= 0xdfff;
    const pairsBackward = code >= 0xdc00 && previous >= 0xd800 && previous <= 0xdbff;
    if (pairsForward || pairsBackward) return unit;
    return '\\u' + code.toString(16);
  });
}

// Replaces every long text inside a value by its digest form, and then a value that is still too long.
export function shrink(value) {
  if (typeof value === 'string') {
    const whole = wholeText(value);
    if (whole.length > longText) return shrunk(whole);
    return whole;
  }
  if (value === null || typeof value !== 'object') return value;
  const children = shrinkChildren(value);
  const json = JSON.stringify(children);
  if (json.length > longJson) return { jsonLength: json.length, sha256: sha256(json) };
  return children;
}

function shrinkChildren(value) {
  if (Array.isArray(value)) return value.map(shrink);
  const result = {};
  for (const [key, child] of Object.entries(value)) result[key] = shrink(child);
  return result;
}

// A long made-up text, written in a file as its pieces: a piece is a text, `[text, times]`, or
// `{ "count": n, "before": text, "between": text }` for `before + 0`, `before + 1`, ... joined by `between`.
export function made(pieces) {
  let text = '';
  for (const piece of pieces) {
    if (typeof piece === 'string') text += piece;
    else if (Array.isArray(piece)) text += piece[0].repeat(piece[1]);
    else text += Array.from({ length: piece.count }, (_, index) => piece.before + index).join(piece.between);
  }
  return text;
}

function lineOf(entry) {
  return JSON.stringify(entry);
}

// Every text an old answer gave, with the first file and case that holds it.
export class Answers {
  constructor() {
    this.where = new Map();
  }

  add(place, value) {
    for (const text of textsIn(value)) {
      if (!this.where.has(text)) this.where.set(text, place);
    }
  }

  // The first place whose text matches, or null.
  find(matcher) {
    for (const [text, place] of this.where) {
      if (matcher.test(text)) return place;
    }
    return null;
  }
}

// Writes `{ from, cases: [{ name, input, output | error }] }`. `run` gets the input as its arguments. An entry may
// carry a third member, a check of the answer: a case that does not show what its name says stops the generator.
// `extra`, when given, adds members to each case after its answer (the requests a page check sent).
export async function namedCases(tools, name, from, run, entries, answers, extra) {
  const lines = [];
  const names = new Set();
  for (const [caseName, input, shows] of entries) {
    if (names.has(caseName)) throw new Error(name + ' has two cases named "' + caseName + '".');
    names.add(caseName);
    const answer = await answerOf(run, input);
    if (shows && !shows(answer.output, answer.error)) {
      throw new Error(name + ', case "' + caseName + '" does not show what its name says: ' + JSON.stringify(answer).slice(0, 600));
    }
    answers?.add(name + '.json: ' + caseName, answer);
    lines.push(lineOf({ name: caseName, input: shrink(input), ...shrinkAnswer(answer), ...extra?.() }));
  }
  tools.file(name + '.json', '{\n"from": ' + JSON.stringify(from) + ',\n"cases": [\n' + lines.join(',\n') + '\n]\n}\n');
  return lines.length;
}

async function answerOf(run, input) {
  try {
    return { output: await run(...input) };
  } catch (error) {
    return { error: error.message };
  }
}

function shrinkAnswer(answer) {
  if ('error' in answer) return answer;
  return { output: shrink(answer.output) };
}

let recordings = 0;

// Runs an old test file with `node:test` replaced by a list, and with the old modules it imports replaced by copies that
// write down every call: the name of the test, the function, what it got and what it answered.
export async function recordOldTest(testFile, modules) {
  globalThis.publicToolsGoldenTests = [];
  globalThis.publicToolsGoldenCalls = [];
  const asModule = (source) => 'data:text/javascript,' + encodeURIComponent(source);
  const collector = 'export function test(name, run) { globalThis.publicToolsGoldenTests.push({ name, run }); }\nexport default test;\n';
  const wrappers = new Map();
  for (const [ending, realFile] of Object.entries(modules)) wrappers.set(ending, await wrapperOf(realFile));
  // A new address each time, so a second run in the same process loads the old test again.
  recordings += 1;
  const marker = '?publicToolsRecorded=' + recordings;
  registerHooks({
    resolve(specifier, context, next) {
      const fromRecordedTest = context.parentURL?.endsWith(marker);
      if (!fromRecordedTest) return next(specifier, context);
      if (specifier === 'node:test') return { url: asModule(collector), shortCircuit: true };
      for (const [ending, source] of wrappers) {
        if (specifier.endsWith(ending)) return { url: asModule(source), shortCircuit: true };
      }
      return next(specifier, context);
    },
  });
  await import(pathToFileURL(testFile).href + marker);
  const tests = [];
  for (const { name, run } of globalThis.publicToolsGoldenTests) {
    globalThis.publicToolsGoldenCalls = [];
    await withStandingClock(run);
    tests.push({ name, calls: globalThis.publicToolsGoldenCalls });
  }
  return tests;
}

async function wrapperOf(realFile) {
  const real = pathToFileURL(realFile).href;
  const module = await import(real);
  const lines = [`import * as real from ${JSON.stringify(real)};`, 'const record = globalThis.publicToolsGoldenRecord;'];
  for (const [name, value] of Object.entries(module)) {
    const isClass = typeof value === 'function' && /^class\b/.test(Function.prototype.toString.call(value));
    if (typeof value !== 'function' || isClass) {
      lines.push(`export const ${name} = real.${name};`);
      continue;
    }
    lines.push(`export function ${name}(...input) { return record(${JSON.stringify(name)}, real.${name}, input); }`);
  }
  return lines.join('\n') + '\n';
}

// Arguments that are left out at the end of a call stay out of the file.
function writtenInput(input) {
  const kept = input.map((value) => (typeof value === 'function' ? 'the made-up web of the test, written under "web"' : value));
  while (kept.length > 0 && kept[kept.length - 1] === undefined) kept.pop();
  return JSON.parse(JSON.stringify(kept));
}

function errorOf(error) {
  if (error instanceof Error) return { error: error.message, errorType: error.constructor.name };
  return { error: String(error), errorType: typeof error };
}

function answerText(answer) {
  const headers = Object.fromEntries(answer.headers?.entries?.() ?? []);
  return { status: answer.status, headers, body: answer.body };
}

// A function handed to an old function (the made-up web of a test) is replaced by one that writes down what it was
// asked and what it answered.
function watched(fetchResource, exchanges) {
  return async (url, domain, options = {}) => {
    const asked = { url: String(url?.href ?? url), domain, accept: options.accept ?? null, statusOnly: Boolean(options.statusOnly),
      byteLimit: options.byteLimit ?? null };
    try {
      const answer = await fetchResource(url, domain, options);
      exchanges.push({ ...asked, answer: answerText(answer) });
      return answer;
    } catch (error) {
      exchanges.push({ ...asked, failure: { ...errorOf(error), code: error?.code ?? null } });
      throw error;
    }
  };
}

// The order in which requests run at once is not part of the old answer, so the exchanges are sorted.
function sortedExchanges(exchanges) {
  const keyed = exchanges.map((exchange) => [JSON.stringify(exchange), exchange]);
  keyed.sort(([left], [right]) => (left < right ? -1 : Number(left > right)));
  return keyed.map(([, exchange]) => shrink(exchange));
}

globalThis.publicToolsGoldenRecord = function record(name, run, input) {
  const exchanges = [];
  const handed = input.map((value) => (typeof value === 'function' ? watched(value, exchanges) : value));
  const entry = { call: name, input: shrink(writtenInput(input)) };
  globalThis.publicToolsGoldenCalls.push(entry);
  const finish = (answer) => {
    if (exchanges.length > 0) entry.web = sortedExchanges(exchanges);
    Object.assign(entry, answer);
  };
  let output;
  try {
    output = run(...handed);
  } catch (error) {
    finish(errorOf(error));
    throw error;
  }
  if (typeof output?.then !== 'function') {
    finish({ output: shrink(JSON.parse(JSON.stringify(output ?? null))) });
    return output;
  }
  return output.then((value) => {
    finish({ output: shrink(JSON.parse(JSON.stringify(value ?? null))) });
    return value;
  }, (error) => {
    finish(errorOf(error));
    throw error;
  });
};

// Four old tests stop the clock at 1.5 seconds. Here the clock they read stands still: writing every call down costs
// time of its own on a busy machine, and the file holds what was called, not how long it took. The Rust tests keep the
// limits.
async function withStandingClock(act) {
  const clock = performance.now;
  performance.now = () => 0;
  try {
    return await act();
  } finally {
    performance.now = clock;
  }
}

export function oldTestFile(tools, name, from, tests, answers) {
  const lines = [];
  for (const test of tests) {
    if (test.calls.length === 0) throw new Error('The old test "' + test.name + '" called no old function.');
    for (const [index, call] of test.calls.entries()) {
      answers?.add(name + '.json: ' + test.name, call.output ?? call.error);
      lines.push(lineOf({ test: test.name, step: index + 1, ...call }));
    }
  }
  tools.file(name + '.json', '{\n"from": ' + JSON.stringify(from) + ',\n"calls": [\n' + lines.join(',\n') + '\n]\n}\n');
  return { tests: tests.length, calls: lines.length };
}

// Every text the old answers hold, so the sentences of the old file can be looked for in them.
export function textsIn(value, into = new Set()) {
  if (typeof value === 'string') into.add(value);
  else if (Array.isArray(value)) for (const child of value) textsIn(child, into);
  else if (value !== null && typeof value === 'object') for (const child of Object.values(value)) textsIn(child, into);
  return into;
}

function escapedPattern(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

// The texts of an old file that a person reads: literals with a space in them. A template stands with `{…}` for each
// value it puts in, the way the ledger writes it.
export async function sentencesOf(parser, path) {
  const source = await readFile(path, 'utf8');
  const tree = parser.parse(source, { sourceType: 'module', plugins: ['typescript', 'decorators'] });
  const found = [];
  const visit = (node) => {
    if (Array.isArray(node)) {
      for (const child of node) visit(child);
      return;
    }
    if (node === null || typeof node !== 'object') return;
    const literal = literalOf(node);
    if (literal) {
      found.push({ line: node.loc.start.line, ...literal });
      return;
    }
    for (const [key, child] of Object.entries(node)) {
      if (key !== 'loc' && key !== 'comments' && key !== 'leadingComments' && key !== 'trailingComments') visit(child);
    }
  };
  visit(tree.program);
  return found.filter(({ parts }) => parts.join('').includes(' '));
}

function literalOf(node) {
  if (node.type === 'StringLiteral') return { parts: [node.value] };
  if (node.type !== 'TemplateLiteral') return null;
  return { parts: node.quasis.map((quasi) => quasi.value.cooked) };
}

export function ledgerForm(parts) {
  return parts.join('{…}');
}

export function matcherOf(parts) {
  return new RegExp(parts.map(escapedPattern).join('[\\s\\S]*?'));
}
