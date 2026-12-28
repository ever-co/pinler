// SPDX-License-Identifier: Apache-2.0
// Writes contracts/auth/route-rules.json: for every operation of the old API, which guard ran before it and the five
// marks the old guard read, each with its value and whether it sat on the route or on its group. Read once from the
// built old code, so a module takes its access rules from the file and a check compares them.
//   node tools/route-rules.mjs [--check] [--old <built checkout of the branch old>]
import { readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { readCsv } from './csv.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
export const rulesFile = join(root, 'contracts', 'auth', 'route-rules.json');
const ledgerFile = join(root, 'port', 'operations.csv');

// The marks in the order of the file. The old guard read the account mark and the demo mark on the route, then on its
// group; the three others on the route only.
export const marks = [
  { name: 'IntegrationAccess', field: 'integration_access', group: false },
  { name: 'AccountRequired', field: 'account_required', group: true },
  { name: 'OpenToViewers', field: 'open_to_viewers', group: false },
  { name: 'OwnersOnly', field: 'owners_only', group: false },
  { name: 'DemoUnavailable', field: 'demo_unavailable', group: true },
];
const guards = ['TenantGuard', 'PublicToolCaller'];
const requestMethods = ['GET', 'POST', 'PUT', 'DELETE', 'PATCH', 'ALL', 'OPTIONS', 'HEAD'];

async function oldCode(old) {
  createRequire(join(old, 'apps/api/package.json'))('reflect-metadata');
  const load = (path) => import(pathToFileURL(join(old, 'apps/api/dist', path)).href);
  const [app, access, demo, tools] = await Promise.all(
    ['app.js', 'access.js', 'demo.js', 'public-tools.controller.js'].map(load),
  );
  const decorators = Object.fromEntries(marks.map(({ name }) => [name, access[name] ?? demo[name]]));
  const guardClasses = { TenantGuard: access.TenantGuard, PublicToolCaller: tools.PublicToolCaller };
  return { app, decorators, guardClasses };
}

const templateOf = (base, path) => {
  const segments = [base, path].join('/').split('/').filter(Boolean);
  return '/' + segments.map((segment) => (segment.startsWith(':') ? '{' + segment.slice(1) + '}' : segment)).join('/');
};

function guardOf(code, Controller, handler) {
  const used = [Controller, handler].flatMap((target) => Reflect.getMetadata('__guards__', target) ?? []);
  const names = guards.filter((name) => used.includes(code.guardClasses[name]));
  if (used.length !== names.length || names.length > 1) {
    throw new Error(Controller.name + '.' + handler.name + ' runs a guard this tool does not know.');
  }
  return names[0] ?? null;
}

function markOf(code, Controller, handler, mark) {
  const key = code.decorators[mark.name].KEY;
  const own = Reflect.getMetadata(key, handler);
  const ofGroup = Reflect.getMetadata(key, Controller);
  if (ofGroup !== undefined && !mark.group) {
    throw new Error(Controller.name + ' carries ' + mark.name + ', which the old guard read on a route only.');
  }
  if (own !== undefined) return { value: own, on: 'route' };
  if (ofGroup !== undefined) return { value: ofGroup, on: 'group' };
  return null;
}

// Whether a mark is set, in the form of the file: the scope, true, or the text with its place.
function written(mark, found) {
  if (mark.group) return found;
  if (mark.name === 'IntegrationAccess') return found?.value ?? null;
  return found?.value === true;
}

function oldOperations(code) {
  const operations = new Map();
  for (const Controller of Reflect.getMetadata('controllers', code.app.AppModule)) {
    const base = [Reflect.getMetadata('path', Controller)].flat().find(Boolean) ?? '';
    const names = Object.getOwnPropertyNames(Controller.prototype).filter((name) => name !== 'constructor');
    for (const name of names) {
      const handler = Object.getOwnPropertyDescriptor(Controller.prototype, name).value;
      const paths = typeof handler === 'function' ? Reflect.getMetadata('path', handler) : undefined;
      if (paths === undefined) continue;
      const method = requestMethods[Reflect.getMetadata('method', handler)];
      const rule = { group: Controller.name, guard: guardOf(code, Controller, handler) };
      for (const mark of marks) rule[mark.field] = written(mark, markOf(code, Controller, handler, mark));
      for (const path of [paths].flat()) operations.set(method + ' ' + templateOf(base, path), rule);
    }
  }
  return operations;
}

export async function rulesText(old) {
  const code = await oldCode(old);
  const found = oldOperations(code);
  const ledger = await readCsv(ledgerFile);
  const lines = [];
  for (const row of ledger) {
    const name = row.method + ' ' + row.path;
    const rule = found.get(name);
    if (!rule) throw new Error(name + ' is in port/operations.csv and in no old controller.');
    found.delete(name);
    lines.push(JSON.stringify(name) + ': ' + JSON.stringify({ operation: row.operation, ...rule }));
  }
  if (found.size) throw new Error('Old operations the ledger does not name: ' + [...found.keys()].join(', '));
  const about = 'The access rules of every operation of the old API, one per row of port/operations.csv. `group` is '
    + 'the old controller class, `guard` the guard that ran before the handler (TenantGuard: a credential is needed; '
    + 'PublicToolCaller: the free tools, a credential is optional; null: none, the handler checks what it needs). A '
    + 'mark that was not set is null or false; `on` says whether the old guard found a mark on the route or on its '
    + 'group. Written by tools/route-rules.mjs from the built old code.';
  const from = ['apps/api/src/access.ts', 'apps/api/src/demo.ts', 'apps/api/src/public-tools.controller.ts',
    'apps/api/src/app.ts'];
  const head = '{\n"about": ' + JSON.stringify(about) + ',\n"from": ' + JSON.stringify(from);
  return head + ',\n"operations": {\n' + lines.join(',\n') + '\n}\n}\n';
}

async function main() {
  const { values } = parseArgs({ options: {
    check: { type: 'boolean', default: false },
    old: { type: 'string', default: resolve(root, '../pinler-old') },
  } });
  const wanted = await rulesText(resolve(values.old));
  if (!values.check) {
    await writeFile(rulesFile, wanted);
    console.info('route-rules.json written');
    return;
  }
  const kept = (await readFile(rulesFile, 'utf8')).replaceAll('\r\n', '\n');
  if (kept === wanted) {
    console.info('route-rules.json equals the old code');
    return;
  }
  console.error('route-rules.json differs from the old code: run node tools/route-rules.mjs');
  process.exitCode = 1;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await main();
