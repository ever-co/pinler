// SPDX-License-Identifier: Apache-2.0
// The ledger of the old code in port/: its tables, how many rows the scan of the old code found, and what a row is called.
//
// The scan reads names and sentences that the old code writes out. Those it builds (a prefix and a list, a sentence a
// decorator puts on a route) stand in port/built/<table>.csv, with the old place that builds them, and get their row
// from `node tools/port-ledger.mjs --built`. The check refuses a ledger that lost one of them, so a new scan cannot
// drop them without anybody noticing.
import { existsSync } from 'node:fs';
import { readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { csvColumns, formatCsv, parseCsv, readCsv } from './csv.mjs';
import { startedAs } from './lib/self-test.mjs';

export const tables = {
  files: { rows: 1303, title: 'Files', key: ['file'], name: (row) => row.file },
  operations: { rows: 283, title: 'Operations', key: ['method', 'path'], name: (row) => row.method + ' ' + row.path },
  tools: { rows: 243, title: 'Tools', key: ['tool'], name: (row) => row.tool },
  pages: { rows: 26, title: 'Pages', key: ['file'], name: (row) => row.address },
  sections: { rows: 19, title: 'Sections', key: ['section'], name: (row) => row.section },
  jobs: { rows: 17, title: 'Jobs', key: ['name', 'how', 'file'], name: (row) => row.name },
  texts: { rows: 4438, title: 'Texts', key: ['file', 'text'], name: (row) => '"' + row.text.replaceAll('\n', ' ').slice(0, 80) + '"' },
  limits: { rows: 209, title: 'Limits', key: ['file', 'name'], name: (row) => row.name },
  settings: { rows: 129, title: 'Settings', key: ['key'], name: (row) => row.key },
  columns: { rows: 666, title: 'Columns', key: ['table', 'column'], name: (row) => row.table + '.' + row.column },
  tests: { rows: 847, title: 'Tests', key: ['file', 'case'], name: (row) => row.file + ': ' + row.case },
};

// Filled in by people; every other column of a table is what the old code says.
const decided = ['owner', 'status', 'target', 'proof'];
// A built row names its owner and says where and how the old code builds it.
const builtOnly = ['owner', 'built_at', 'why'];

export async function readLedger(root) {
  const read = Object.keys(tables).map(async (table) => [table, await readCsv(join(root, 'port', table + '.csv'))]);
  return Object.fromEntries(await Promise.all(read));
}

const tableFile = (root, table) => join(root, 'port', table + '.csv');
const builtFile = (root, table) => join(root, 'port', 'built', table + '.csv');

async function tableColumns(root, table) {
  return csvColumns(await readFile(tableFile(root, table), 'utf8'));
}

// The columns a built row must have: those of its table that come from the old code, then its own.
async function builtProblemsOfColumns(root, table, columns) {
  const found = (await tableColumns(root, table)).filter((column) => !decided.includes(column));
  const wanted = [...found, ...builtOnly];
  const isSame = wanted.join(',') === columns.join(',');
  return isSame ? [] : ['port/built/' + table + '.csv must have the columns ' + wanted.join(',')];
}

export async function readBuilt(root) {
  const built = {};
  for (const table of Object.keys(tables)) {
    const file = builtFile(root, table);
    if (!existsSync(file)) continue;
    const text = await readFile(file, 'utf8');
    const problems = await builtProblemsOfColumns(root, table, csvColumns(text));
    if (problems.length) throw new Error(problems[0]);
    built[table] = parseCsv(text);
  }
  return built;
}

const keyOf = (table, row) => JSON.stringify(tables[table].key.map((column) => row[column]));
const scannedColumns = (built) => Object.keys(built).filter((column) => !builtOnly.includes(column));

function differences(row, built) {
  const columns = [...scannedColumns(built), 'owner'];
  return columns.filter((column) => row[column] !== built[column]);
}

// What the ledger misses or says differently from port/built/.
export function builtProblems(ledger, built) {
  const problems = [];
  for (const [table, rows] of Object.entries(built)) {
    const byKey = new Map(ledger[table].map((row) => [keyOf(table, row), row]));
    for (const wanted of rows) {
      const name = 'port/' + table + '.csv: ' + tables[table].name(wanted);
      if (!wanted.built_at || !wanted.why) problems.push(name + ' stands in port/built/ without the place that builds it and how');
      const row = byKey.get(keyOf(table, wanted));
      if (!row) problems.push(name + ' is missing; ' + wanted.built_at + ' builds it. Run node tools/port-ledger.mjs --built');
      const changed = row ? differences(row, wanted) : [];
      if (changed.length) problems.push(name + ' differs from port/built/' + table + '.csv in ' + changed.join(', ') + '. Run node tools/port-ledger.mjs --built');
    }
  }
  return problems;
}

// The ledger with every built row in it: a row that is there gets the built values, a missing one comes at the end, open.
export function withBuilt(ledger, built) {
  const result = { ...ledger };
  for (const [table, rows] of Object.entries(built)) {
    const own = ledger[table].map((row) => ({ ...row }));
    const byKey = new Map(own.map((row) => [keyOf(table, row), row]));
    for (const wanted of rows) {
      const values = Object.fromEntries([...scannedColumns(wanted), 'owner'].map((column) => [column, wanted[column]]));
      const row = byKey.get(keyOf(table, wanted));
      if (row) Object.assign(row, values);
      else own.push({ ...values, status: 'open', target: '', proof: '' });
    }
    result[table] = own;
  }
  return result;
}

export async function writeBuilt(root) {
  const built = await readBuilt(root);
  const ledger = withBuilt(await readLedger(root), built);
  for (const table of Object.keys(built)) {
    await writeFile(tableFile(root, table), formatCsv(await tableColumns(root, table), ledger[table]));
  }
  return Object.keys(built);
}

const { isCommand } = startedAs(import.meta.url, 'port ledger');
if (isCommand && process.argv.includes('--built')) {
  const written = await writeBuilt(resolve('.'));
  console.info(written.length ? 'built rows are in port/' + written.join('.csv, port/') + '.csv' : 'port/built/ holds no row');
}
