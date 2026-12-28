// SPDX-License-Identifier: Apache-2.0
// Records the tools of the old server: what each one is called, says and takes, and what it asks of the API for a given
// input. The new tool server is measured against these files.
//   node tests/record/tools/record.mjs [--old <checkout of the branch old>]
// It writes contracts/tools/ and tests/golden/tools/. The same old code gives the same bytes.
import { execFileSync } from 'node:child_process';
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { runInNewContext } from 'node:vm';
import { parseArgs } from 'node:util';
import { answerCases, doorCases, originCases, protocolCases, signedTokens, trustedOrigins } from './conversations.mjs';
import { formatChecks } from './formats.mjs';
import { callers, plainAnswer, startOldServer } from './old-server.mjs';
import { allowsNull, alternatives, brokenInputs, sample, someNode } from './samples.mjs';

const repository = resolve(import.meta.dirname, '../../..');
const { values } = parseArgs({ options: { old: { type: 'string', default: resolve(repository, '../pinler-old') } } });
const oldCode = resolve(values.old);
const contracts = join(repository, 'contracts/tools');
const golden = join(repository, 'tests/golden/tools');

const byName = (left, right) => (left < right ? -1 : 1);
const asFile = (value) => JSON.stringify(value, null, 2) + '\n';
const asLines = (entries) => entries.map((entry) => JSON.stringify(entry) + '\n').join('');
const textOf = (result) => result.content[0].text;
const keptHeaders = ['content-type', 'idempotency-key'];

// The old test keeps the two maps as plain objects before its first case.
async function oldMap() {
  const source = await readFile(join(oldCode, 'apps/mcp/test/parity.test.mjs'), 'utf8');
  const maps = source.slice(source.indexOf('const coverage = {'), source.indexOf('\ntest('));
  return JSON.parse(runInNewContext(maps + '\nJSON.stringify({ coverage, exempt, workspaceLinks })'));
}

function requestOf({ method, path, headers, body, waitSeconds }) {
  const kept = Object.fromEntries(keptHeaders.filter((name) => headers[name] !== undefined).map((name) => [name, headers[name]]));
  return { method, path, headers: kept, ...(body === '' ? {} : { body }), waitSeconds };
}

// Everything, the least, nothing where nothing is allowed, every other shape, and members nobody knows.
function waysFor(schema) {
  const ways = { everything: { everything: true }, required: {}, unknown: { everything: true, unknownMember: true } };
  if (someNode(schema, allowsNull)) ways.empty = { everything: true, empty: true };
  let shapes = 1;
  someNode(schema, (part) => {
    shapes = Math.max(shapes, alternatives(part).length);
    return false;
  });
  for (let option = 1; option < shapes; option += 1) ways['shape ' + (option + 1)] = { everything: true, option };
  return ways;
}

async function recordCalls(server, tools) {
  const lines = [];
  for (const tool of tools) {
    for (const [way, how] of Object.entries(waysFor(tool.inputSchema))) {
      const input = sample(tool.inputSchema, tool.name, how);
      const { result, error, asked } = await server.call(tool.name, input);
      if (error || result.isError) throw new Error(tool.name + ', ' + way + ': ' + (error?.message ?? textOf(result)));
      const answer = textOf(result) === JSON.stringify(plainAnswer.body) ? {} : { answer: textOf(result) };
      lines.push({ tool: tool.name, way, input, requests: asked.map(requestOf), ...answer });
    }
  }
  return lines;
}

// One sentence for each rule as it stands in a schema. The same rule of another tool gives the same one.
async function recordRefusals(server, tools) {
  const seen = new Set();
  const lines = [];
  for (const { name, inputSchema } of tools) {
    const input = sample(inputSchema, name, { everything: true });
    for (const { rule, path, schema, input: broken } of brokenInputs(inputSchema, input)) {
      const { description, properties, items, ...own } = schema;
      const key = JSON.stringify([rule, rule === 'required' ? schema.properties[path.at(-1)] : own]);
      if (seen.has(key)) continue;
      const { result, error, asked } = await server.call(name, broken);
      if (error) throw new Error(name + ', ' + rule + ': ' + error.message);
      if (!result.isError && rule === 'twice') continue;
      seen.add(key);
      lines.push({ rule, tool: name, at: path.join('.'), ...(result.isError ? { refusal: textOf(result) } : { accepted: asked.map(requestOf) }) });
    }
  }
  return lines;
}

async function recordFormats(server, tools) {
  const lines = [];
  for (const { format, tool, at, values: examples } of formatChecks(tools)) {
    const { inputSchema } = tools.find(({ name }) => name === tool);
    for (const value of examples) {
      const input = sample(inputSchema, tool, { everything: true });
      const holder = at.slice(0, -1).reduce((inner, step) => inner[step], input);
      holder[at.at(-1)] = value;
      const { result } = await server.call(tool, input);
      lines.push({ format, tool, at: at.join('.'), value, ...(result.isError ? { refusal: textOf(result) } : { accepted: true }) });
    }
  }
  return lines;
}

// Headers of the connection, not of the server.
const ofConnection = ['connection', 'content-length', 'date', 'keep-alive', 'transfer-encoding'];

// A list of tools stands in the schemas already, here its length is enough.
function shortened(text) {
  if (!text.startsWith('{')) return text;
  const answer = JSON.parse(text);
  if (answer.result?.tools) answer.result.tools = answer.result.tools.length + ' tools';
  return answer;
}

async function recordConversations(server, cases) {
  const lines = [];
  for (const { name, shown, request, check, api } of cases) {
    const { status, headers, text, checks, asked } = await server.send(request, { check, api });
    const kept = Object.fromEntries(Object.entries(headers).filter(([header]) => !ofConnection.includes(header)));
    const sent = shown ? { ...request, headers: undefined, body: undefined, shown } : request;
    const credential = checks[0]?.headers.authorization;
    const before = { ...(check && { check }), ...(api && { api }), ...(credential && { checkedWith: credential, checkWaitSeconds: checks[0].waitSeconds }) };
    lines.push({ name, request: sent, ...before, ...(asked.length > 0 && { requests: asked.map(requestOf) }), status, headers: kept, body: shortened(text) });
  }
  return lines;
}

async function recordWith(settings, cases) {
  const server = await startOldServer(oldCode, settings);
  try {
    return await recordConversations(server, cases);
  } finally {
    await server.stop();
  }
}

async function write(folder, name, text) {
  await writeFile(join(folder, name), text);
}

// The file goes on with the operations of the new server that are no tool. The old code knows nothing of them.
async function exemptionsOfNewOperations(old) {
  const text = await readFile(join(contracts, 'exemptions.json'), 'utf8').catch(() => '{}');
  const added = Object.entries(JSON.parse(text)).filter(([operation]) => !Object.hasOwn(old, operation));
  return Object.fromEntries(added);
}

const { coverage, exempt, workspaceLinks } = await oldMap();
const operationOf = Object.fromEntries(Object.entries(coverage).map(([operation, tool]) => [tool, operation]));
const server = await startOldServer(oldCode);
try {
  const lists = {};
  for (const caller of callers) lists[caller] = (await server.message(caller, 'tools/list')).result.tools;
  const tools = lists.operator.toSorted((left, right) => byName(left.name, right.name));
  const unmapped = tools.filter(({ name }) => !operationOf[name] && !workspaceLinks.includes(name));
  if (unmapped.length > 0) throw new Error('No operation is known for ' + unmapped.map(({ name }) => name).join(', ') + '.');

  const calls = await recordCalls(server, tools);
  const refusals = await recordRefusals(server, tools);
  const formats = await recordFormats(server, tools);
  const { settings, cases: tokenCases } = await signedTokens(oldCode);
  const conversations = {
    door: [...await recordConversations(server, doorCases), ...await recordWith(trustedOrigins, originCases)],
    protocol: await recordConversations(server, protocolCases),
    answers: await recordConversations(server, answerCases),
    'signed-tokens': await recordWith(settings, tokenCases),
  };
  for (const folder of [join(contracts, 'schemas'), golden]) {
    await rm(folder, { recursive: true, force: true });
    await mkdir(folder, { recursive: true });
  }
  for (const tool of tools) await write(join(contracts, 'schemas'), tool.name + '.json', asFile({ operationId: operationOf[tool.name] ?? null, ...tool }));
  await write(contracts, 'visibility.json', asFile(Object.fromEntries(['read', 'research'].map((caller) =>
    [caller, lists[caller].map(({ name }) => name).toSorted(byName)]))));
  await write(contracts, 'exemptions.json', asFile({ ...exempt, ...await exemptionsOfNewOperations(exempt) }));
  const commit = execFileSync('git', ['rev-parse', 'HEAD'], { cwd: oldCode, encoding: 'utf8' }).trim();
  await write(golden, 'source.json', asFile({ commit }));
  await write(golden, 'requests.jsonl', asLines(calls));
  await write(golden, 'refusals.jsonl', asLines(refusals));
  await write(golden, 'formats.jsonl', asLines(formats));
  for (const [name, lines] of Object.entries(conversations)) await write(golden, name + '.jsonl', asLines(lines));
  console.info([tools.length + ' tools', callers.map((caller) => caller + ' sees ' + lists[caller].length).join(', '),
    Object.keys(exempt).length + ' exemptions', calls.length + ' calls', refusals.length + ' refusals', formats.length + ' values of formats',
    ...Object.entries(conversations).map(([name, lines]) => name + ': ' + lines.length)].join('\n'));
} finally {
  await server.stop();
}
