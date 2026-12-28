// SPDX-License-Identifier: Apache-2.0
// The ledger of the old test cases of spec 022: one row per case, the cases a loop makes counted one by one, each
// with its new home (the task that ports it and the golden file that holds what the old code answered). The cases
// come from the recorded runs of the old tests (names as the old run made them, loops included) and, for an old file
// that is not recorded, from the names written in it.
//
//   node tests/record/extensions/old-cases.mjs           lists every old case without a row, and every row without a case
//   node tests/record/extensions/old-cases.mjs --write   adds a row for each case that has none; no row is changed
import { readFile, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, '../../..');
export const ledgerFile = join(here, 'old-cases.csv');
const goldenFolder = 'tests/golden/extensions';

// The table "Old test files" of files.md: the old file and the tasks that port its cases.
export const oldFiles = [
  ['packages/providers/test/providers.test.mjs', 'T560 T561'],
  ['packages/providers/test/sitemaps.test.mjs', 'T521 T562'],
  ['packages/providers/test/audit-bounds.test.mjs', 'T521 T562'],
  ['packages/providers/test/structured-page.test.mjs', 'T559'],
  ['packages/providers/test/served-pages.test.mjs', 'T562'],
  ['packages/providers/test/suppliers.test.mjs', 'T563 T565 T567 T569 T547'],
  ['packages/providers/test/citation-evidence.test.mjs', 'T524'],
  ['packages/providers/test/numbered-citations.test.mjs', 'T524'],
  ['packages/providers/test/observed-model.test.mjs', 'T524'],
  ['packages/providers/test/search-surface-evidence.test.mjs', 'T524'],
  ['packages/providers/test/rank-coverage.test.mjs', 'T523'],
  ['packages/providers/test/autocomplete.test.mjs', 'T523'],
  ['packages/providers/test/keyword-overview.test.mjs', 'T536'],
  ['packages/providers/test/commercial-research.test.mjs', 'T565 T566'],
  ['packages/providers/test/market-mentions.test.mjs', 'T565 T566'],
  ['packages/providers/test/serpapi-receipts.test.mjs', 'T563'],
  ['packages/providers/test/searchapi.test.mjs', 'T567'],
  ['packages/providers/test/searchapi-consumers.test.mjs', 'T567'],
  ['packages/providers/test/searchapi-resolve.test.mjs', 'T567'],
  ['packages/providers/test/local-grid.test.mjs', 'T568'],
  ['packages/providers/test/prism.test.mjs', 'T570'],
  ['packages/providers/test/google-properties.test.mjs', 'T546'],
  ['packages/providers/test/writers.test.mjs', 'T532 T517'],
  ['packages/providers/test/packs.test.mjs', 'T553'],
  ['packages/providers/test/outbound.test.mjs', 'T526'],
  ['packages/providers/test/public-checks.test.mjs', 'T526', { onlyLine: 248 }],
  ['apps/api/test/github-reader.test.mjs', 'T541'],
  ['apps/api/test/listing-reader.test.mjs', 'T522'],
];

const stemOf = (file) => file.split('/').at(-1).replace('.test.mjs', '');

// Names written as a plain text in `test('...')` or `t.test('...')`, with their line.
function writtenCases(source) {
  const cases = [];
  const call = /\b(?:test|t\.test|it)\(\s*(['"`])((?:\\.|(?!\1).)*)\1/g;
  source.split('\n').forEach((text, at) => {
    for (const match of text.matchAll(call)) {
      const isTemplate = match[1] === '`' && match[2].includes('${');
      if (!isTemplate) cases.push({ name: match[2].replace(/\\(.)/g, '$1'), line: at + 1 });
    }
  });
  return cases;
}

async function recordedCases(file) {
  const recorded = join(root, goldenFolder, 'old-' + stemOf(file) + '.json');
  let text;
  try {
    text = await readFile(recorded, 'utf8');
  } catch {
    return undefined;
  }
  const { tests } = JSON.parse(text);
  const record = goldenFolder + '/old-' + stemOf(file) + '.json';
  return tests.map((test) => ({ name: test.name.join(' / '), line: test.line, record }));
}

export async function oldCases(oldCode) {
  const cases = [];
  for (const [file, task, options = {}] of oldFiles) {
    const recorded = await recordedCases(file);
    const written = recorded ?? writtenCases(await readFile(join(oldCode, file), 'utf8'));
    const kept = written.filter((one) => options.onlyLine === undefined || one.line === options.onlyLine);
    for (const one of kept) cases.push({ file, line: one.line ?? '', case: one.name, task, record: one.record ?? '' });
  }
  return cases;
}

// A small CSV: a value with a comma, a quote or a line break is quoted.
const cell = (value) => {
  const text = String(value);
  const needsQuotes = /[",\n]/.test(text);
  return needsQuotes ? '"' + text.replaceAll('"', '""') + '"' : text;
};
const columns = ['file', 'line', 'case', 'task', 'record'];

function parseCsv(text) {
  const rows = [];
  let row = [];
  let value = '';
  let quoted = false;
  for (let at = 0; at < text.length; at += 1) {
    const character = text[at];
    if (quoted && character === '"' && text[at + 1] === '"') {
      value += '"';
      at += 1;
    } else if (character === '"') {
      quoted = !quoted;
    } else if (!quoted && character === ',') {
      row.push(value);
      value = '';
    } else if (!quoted && character === '\n') {
      row.push(value);
      rows.push(row);
      row = [];
      value = '';
    } else if (character !== '\r' || quoted) {
      value += character;
    }
  }
  if (value || row.length) rows.push([...row, value]);
  const [head, ...body] = rows;
  return body.map((cells) => Object.fromEntries(head.map((name, at) => [name, cells[at] ?? ''])));
}

const keyOf = (row) => row.file + '\u0000' + row.case;

async function ledgerRows() {
  try {
    return parseCsv(await readFile(ledgerFile, 'utf8'));
  } catch {
    return [];
  }
}

export async function compare(oldCode) {
  const cases = await oldCases(oldCode);
  const rows = await ledgerRows();
  const rowKeys = new Set(rows.map(keyOf));
  const caseKeys = new Set(cases.map(keyOf));
  return {
    cases,
    rows,
    withoutRow: cases.filter((one) => !rowKeys.has(keyOf(one))),
    withoutCase: rows.filter((row) => !caseKeys.has(keyOf(row))),
  };
}

const isEntry = process.argv[1] && resolve(fileURLToPath(import.meta.url)) === resolve(process.argv[1]);
if (isEntry) {
  const oldCode = process.env.PINLER_OLD ?? resolve(root, '../pinler-old');
  const { cases, rows, withoutRow, withoutCase } = await compare(oldCode);
  if (process.argv.includes('--write')) {
    const all = [...rows, ...withoutRow];
    const text = [columns.join(','), ...all.map((row) => columns.map((name) => cell(row[name])).join(','))].join('\n') + '\n';
    await writeFile(ledgerFile, text);
    console.info(withoutRow.length + ' rows added, ' + all.length + ' rows in the ledger');
  } else {
    for (const one of withoutRow) console.error('old case without a row: ' + one.file + ':' + one.line + ' ' + one.case);
    for (const row of withoutCase) console.error('row without an old case: ' + row.file + ':' + row.line + ' ' + row.case);
    console.info(cases.length + ' old cases, ' + rows.length + ' rows');
    process.exitCode = withoutRow.length + withoutCase.length ? 1 : 0;
  }
}
