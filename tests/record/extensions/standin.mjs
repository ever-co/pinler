// SPDX-License-Identifier: Apache-2.0
// Turns the requests the old providers sent in their tests, with the answers the tests gave, into exchange files of the
// stand-in server: one folder per supplier, one file per old test file. Nothing is typed by hand; the source is the
// recorded files `tests/golden/extensions/old-*.json`.
//
//   node tests/record/extensions/standin.mjs [--check]
import { mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '../../..');
export const recordedFolder = join(root, 'tests/golden/extensions');
export const suppliersFolder = join(root, 'tests/standin/suppliers');
// A stand-in that loads the whole folder reads the files that end in .exchanges.json, and there the first exchange that
// fits answers. The recorded files end in .recorded.json, so they answer only a test that loads them by name.
export const recordedSuffix = '.recorded.json';
const marker = 'from-old-tests';

// Which supplier a call reached: the provider it ran, the provider a Google authorization step was for, or the kind
// of old entry point.
function supplierOf(call) {
  if (call.fn.startsWith('GoogleOAuthService.')) return call.input[1];
  if (call.fn === 'runProvider' || call.fn === 'planMetering') return call.input[0];
  if (call.fn === 'runWriter') return call.input[0];
  if (call.fn === 'keywordOverview') return 'dataforseo';
  if (call.fn.startsWith('GitHubReader.') || call.fn.startsWith('GitHubAccount.')) return 'github';
  if (call.fn.startsWith('ListingReader.')) return 'listing-pages';
  return 'page-audit';
}

// A value that differed between the two recordings, or a key: the request of a new run holds another value there.
const isMark = (value) => typeof value === 'string' && /^<[a-z]+:\d+>$/.test(value);
const holdsMark = (value) => /<[a-z]+:\d+>/.test(String(value));

// Members holding a mark are left out of the pattern, so the stand-in answers whatever value a new run sends there.
// A list keeps its length, so a marked item stays as it was recorded.
function withoutMarks(value) {
  if (Array.isArray(value)) return value.map(withoutMarks);
  if (value === null || typeof value !== 'object') return value;
  return Object.fromEntries(Object.entries(value).filter(([, member]) => !isMark(member))
    .map(([name, member]) => [name, withoutMarks(member)]));
}

// The local server of an old test listens on a new port each run (`<origin:1>`): the stand-in matches its path only.
function addressOf(url) {
  const local = /^<origin:\d+>(\/.*)?$/.exec(url);
  if (local) return new URL(local[1] ?? '/', 'http://standin.test');
  return new URL(url);
}

// The whole request must fit, body included, so an exchange never answers a request of another test.
function requestPattern({ method, url, body }) {
  const address = addressOf(url);
  const isLocal = url.startsWith('<origin:');
  const query = Object.fromEntries([...address.searchParams].filter(([, value]) => !holdsMark(value)));
  const pattern = { method: method ?? 'GET', url: (isLocal ? '' : address.origin) + address.pathname };
  if (Object.keys(query).length) pattern.query = query;
  if (body?.json !== undefined) pattern.body = withoutMarks(body.json);
  const isPlainText = typeof body?.text === 'string' && body.text && !holdsMark(body.text);
  if (isPlainText) pattern.bodyIncludes = [body.text];
  return pattern;
}

function answerOf(answer) {
  const headers = Object.fromEntries(Object.entries(answer.headers ?? {}).filter(([name]) => name !== 'content-length'));
  const body = answer.json !== undefined ? { json: answer.json } : { text: answer.text ?? '' };
  return { status: answer.status ?? 200, ...(Object.keys(headers).length && { headers }), ...body };
}

// Each exchange answers once, so a supplier asked the same address twice gets its answers in the recorded order.
// An answer with a { $repeat, count } text or member is built from it by the port; the stand-in does not serve it.
function holdsRepeat(value) {
  if (value === null || typeof value !== 'object') return false;
  if (typeof value.$repeat === 'string') return true;
  return Object.values(value).some(holdsRepeat);
}

// A stand-in file is named after its golden file, without the `old-` or `fixture-` in front.
export function exchangeFiles(recorded) {
  const files = new Map();
  for (const { golden, from, tests } of recorded) {
    const stem = golden.replace(/\.json$/, '').replace(/^(old|fixture)-/, '');
    for (const test of tests) {
      test.calls.forEach((call, callAt) => {
        const supplier = supplierOf(call);
        call.exchanges.forEach((exchange, exchangeAt) => {
          const name = supplier + '/' + stem;
          if (!files.has(name)) files.set(name, { from, exchanges: [], failures: 0, built: 0 });
          const file = files.get(name);
          if (!exchange.answer) {
            file.failures += 1;
            return;
          }
          if (holdsRepeat(exchange.answer)) {
            file.built += 1;
            return;
          }
          file.exchanges.push({
            name: test.name.join(' / ') + ' / call ' + (callAt + 1) + ' / request ' + (exchangeAt + 1),
            request: requestPattern(exchange.request),
            answer: answerOf(exchange.answer),
            times: 1,
          });
        });
      });
    }
  }
  return files;
}

// A file over 1 MB is written one exchange per line, so a page of a thousand rows is one line, not thousands.
const compactFrom = 1024 * 1024;

function fileText(name, { from, exchanges, failures, built }) {
  const about = 'Requests the old code sent in the old test or fixture ' + from + ', with the answers it gave (' + marker + ').'
    + (failures ? ' ' + failures + ' requests failed before an answer and have no exchange.' : '')
    + (built ? ' ' + built + ' answers that hold a text of one repeated character are in the golden file only, as {$repeat, count}.' : '');
  const text = JSON.stringify({ about, exchanges }, null, 2) + '\n';
  if (text.length <= compactFrom) return text;
  const lines = exchanges.map((exchange) => '    ' + JSON.stringify(exchange));
  return '{\n  "about": ' + JSON.stringify(about) + ',\n  "exchanges": [\n' + lines.join(',\n') + '\n  ]\n}\n';
}

async function recordedFiles() {
  const names = (await readdir(recordedFolder)).filter((name) => /^(old|fixture|missing)-.*\.json$/.test(name)).sort();
  return Promise.all(names.map(async (name) => ({ golden: name, ...JSON.parse(await readFile(join(recordedFolder, name), 'utf8')) })));
}

// The files this script owns: those that say they come from the old tests.
async function ownedFiles() {
  const owned = new Map();
  for (const entry of await readdir(suppliersFolder, { recursive: true })) {
    const normal = entry.replaceAll('\\', '/');
    if (!normal.endsWith(recordedSuffix) || !normal.includes('/')) continue;
    const text = await readFile(join(suppliersFolder, normal), 'utf8');
    if (text.includes(marker)) owned.set(normal.slice(0, -recordedSuffix.length), text.replaceAll('\r\n', '\n'));
  }
  return owned;
}

export async function wanted() {
  const texts = new Map();
  for (const [name, file] of exchangeFiles(await recordedFiles())) texts.set(name, fileText(name, file));
  return texts;
}

async function main(check) {
  const files = await wanted();
  const owned = await ownedFiles();
  const names = [...new Set([...files.keys(), ...owned.keys()])].sort();
  const differ = names.filter((name) => files.get(name) !== owned.get(name));
  if (check) {
    for (const name of differ) console.error('stand-in file differs from the recorded answers: ' + name);
    console.info(names.length - differ.length + ' of ' + names.length + ' stand-in files equal the recorded answers');
    process.exitCode = differ.length ? 1 : 0;
    return;
  }
  for (const name of owned.keys()) {
    if (!files.has(name)) await rm(join(suppliersFolder, name + recordedSuffix));
  }
  for (const [name, text] of files) {
    await mkdir(dirname(join(suppliersFolder, name)), { recursive: true });
    await writeFile(join(suppliersFolder, name + recordedSuffix), text);
  }
  console.info(files.size + ' stand-in files written');
}

const isEntry = process.argv[1] && resolve(fileURLToPath(import.meta.url)) === resolve(process.argv[1]);
if (isEntry) await main(process.argv.includes('--check'));
