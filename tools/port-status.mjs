// SPDX-License-Identifier: Apache-2.0
// Writes docs/port-status.md from the ledger in port/. With --check it changes nothing and fails when the page is old.
import { readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readLedger, tables } from './port-ledger.mjs';
import { waitingTests } from './waiting-tests.mjs';

const pageFile = 'docs/port-status.md';

const line = (cells) => '| ' + cells.join(' | ') + ' |';
const count = (rows, status) => rows.filter((row) => row.status === status).length;

// Kinds with few rows are named one by one, the others counted per old file. Their rows stand in port/.
const named = ['operations', 'tools', 'pages', 'sections', 'jobs', 'settings', 'files'];

function openNames(table, rows) {
  if (named.includes(table)) return rows.map((row) => '`' + tables[table].name(row) + '`');
  const perFile = Object.entries(Object.groupBy(rows, ({ file }) => file));
  return perFile.map(([file, found]) => '`' + file + '` ' + found.length);
}

function openRows(owner, ledger) {
  const kinds = Object.keys(tables).map((table) => {
    const open = ledger[table].filter((row) => row.owner === owner && row.status === 'open');
    return { table, open };
  });
  const filled = kinds.filter(({ open }) => open.length);
  if (!filled.length) return [];
  const lines = filled.map(({ table, open }) => '**' + tables[table].title + ':** ' + openNames(table, open).join(', '));
  return ['### ' + (owner || 'nobody'), '', ...lines.flatMap((text) => [text, ''])];
}

function waitingRows(root) {
  const perSpec = Object.entries(Object.groupBy(waitingTests(root), ({ spec }) => spec)).sort();
  if (!perSpec.length) return ['None.', ''];
  const rows = perSpec.map(([spec, found]) => line([spec, found.length, found.map(({ file }) => '`' + file + '`').join(', ')]));
  return [line(['Spec', 'Files', 'Names']), line(['---', '---:', '---']), ...rows, ''];
}

export async function statusPage(root) {
  const ledger = await readLedger(root);
  const all = Object.values(ledger).flat();
  const names = Object.keys(tables);
  const owners = [...new Set(all.map(({ owner }) => owner))].sort();
  const openOf = (rows) => (rows.length ? count(rows, 'open') + ' of ' + rows.length : '');
  return [
    '# What is left to move from the old code',
    '',
    'Written by `node tools/port-status.mjs` from the tables in `port/`. Do not edit it by hand.',
    '',
    count(all, 'open') + ' of ' + all.length + ' rows are open.',
    '',
    '## By kind',
    '',
    line(['Kind', 'Rows', 'Open', 'Ported', 'Replaced', 'Not needed']),
    line(['---', '---:', '---:', '---:', '---:', '---:']),
    ...names.map((table) => {
      const rows = ledger[table];
      const counts = ['open', 'ported', 'replaced', 'not needed'].map((status) => count(rows, status));
      return line([tables[table].title, rows.length, ...counts]);
    }),
    '',
    '## Open rows by part',
    '',
    line(['Part', 'All', ...names.map((table) => tables[table].title)]),
    line(['---', '---:', ...names.map(() => '---:')]),
    ...owners.map((owner) => {
      const own = names.map((table) => ledger[table].filter((row) => row.owner === owner));
      return line([owner || 'nobody', openOf(own.flat()), ...own.map(openOf)]);
    }),
    '',
    '## Browser tests that wait',
    '',
    'Moved from the old app. A test runs as soon as its line `// Waits for spec NNN.` is gone.',
    '',
    ...waitingRows(root),
    '## Open rows by name',
    '',
    'Texts, limits, columns and tests are counted per old file. The tables in `port/` have each of them.',
    '',
    ...owners.flatMap((owner) => openRows(owner, ledger)),
  ].join('\n');
}

export async function pageProblems(root) {
  const current = await readFile(join(root, pageFile), 'utf8').catch(() => '');
  const isCurrent = current.replaceAll('\r\n', '\n') === (await statusPage(root));
  return isCurrent ? [] : [pageFile + ' is not what the ledger says. Run node tools/port-status.mjs'];
}

const isCommand = process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href;
if (isCommand) {
  const root = resolve('.');
  const isCheck = process.argv.includes('--check');
  const [problem] = isCheck ? await pageProblems(root) : [];
  if (problem) throw new Error(problem);
  if (!isCheck) await writeFile(join(root, pageFile), await statusPage(root));
  console.info(pageFile + (isCheck ? ' equals the ledger' : ' is written'));
}
