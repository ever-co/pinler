// SPDX-License-Identifier: Apache-2.0
// Runs methods of the old submissions services without their database. The services are loaded with a mark in their
// address, and only their own imports of the cited sites, the site readings, the writing model and the run that keeps
// events are handed made-up stand-ins; a removal is built by the old code up to the event it hands on. The database is a
// stand-in that answers each read with the rows a case gives and writes down every row the method writes. What the old
// method decides from those rows is what the files keep.
import { registerHooks } from 'node:module';
import { pathToFileURL } from 'node:url';

const mark = 'g29-service';
const asModule = (source) => 'data:text/javascript,' + encodeURIComponent(source);
let installed = false;

function standIns(realUrl) {
  const real = JSON.stringify(realUrl);
  return {
    './cited-sites.js': ['export { citationWindowDays } from ' + real + ';',
      'export async function citedSites() { return globalThis.g29Service.cited(); }'],
    './destination-metrics.js': ['export { targetSite, measuredCapabilities } from ' + real + ';',
      'export async function siteMetrics(db, projectId, sites, window) { return globalThis.g29Service.siteMetrics(sites, window ?? {}); }'],
    '@ever-pinler/providers': ['export * from ' + real + ';',
      'export async function runWriter(...input) { return globalThis.g29Service.runWriter(...input); }'],
    './pinler-runs.js': ['export async function recordPinlerEvent(tx, event) { return globalThis.g29Service.recordEvent(event); }'],
  };
}

function install() {
  if (installed) return;
  installed = true;
  registerHooks({
    resolve(specifier, context, next) {
      const resolved = next(specifier, context);
      if (!context.parentURL?.includes(mark)) return resolved;
      if (specifier === './listing-checks.js') return { url: resolved.url + '?' + mark, shortCircuit: true };
      const lines = standIns(resolved.url)[specifier];
      if (!lines) return resolved;
      return { url: asModule(lines.join('\n')), shortCircuit: true };
    },
  });
}

// `file` is the absolute path of the old module.
export async function oldService(file) {
  install();
  return import(pathToFileURL(file).href + '?' + mark);
}

const tableName = (table) => table?.[Symbol.for('drizzle:Name')] ?? null;

// Each awaited read takes the next answer given for its table, or else the next of `answers`. Writes are kept with the
// table they go to; `returning` gives back `row` with the written values on it, or nothing when no row is given.
export function standInDatabase({ answers = [], tables = {}, row = null } = {}) {
  const queue = [...answers];
  const byTable = Object.fromEntries(Object.entries(tables).map(([name, list]) => [name, [...list]]));
  const writes = [];
  const readOf = (steps) => {
    const from = steps.find(([name]) => name === 'from' || name === 'select');
    const table = tableName(steps.find(([name]) => name === 'from')?.[1][0]);
    if (table && byTable[table]?.length) return byTable[table].shift();
    if (queue.length) return queue.shift();
    throw new Error('The case gave no answer for a read of ' + (table ?? String(from?.[0])));
  };
  const chain = (steps) => new Proxy(function query() {}, {
    get(_target, key) {
      if (key === 'then') {
        return (resolve, reject) => {
          const write = steps.find(([name]) => name === 'set' || name === 'values');
          if (write) {
            const [kind] = steps[0];
            writes.push({ [kind]: tableName(steps[0][1][0]), values: write[1][0] });
            const returned = steps.some(([name]) => name === 'returning');
            if (!returned) return resolve(undefined);
            return resolve(row ? [{ ...row, ...write[1][0] }] : []);
          }
          try {
            return resolve(readOf(steps));
          } catch (error) {
            return reject(error);
          }
        };
      }
      return (...values) => chain([...steps, [key, values]]);
    },
  });
  const db = {
    select: (...values) => chain([['select', values]]),
    selectDistinctOn: (...values) => chain([['select', values]]),
    insert: (table) => chain([['insert', [table]]]),
    update: (table) => chain([['update', [table]]]),
    delete: (table) => chain([['delete', [table]]]),
    transaction: async (work) => work(db),
  };
  return { db, writes, unanswered: () => queue.length + Object.values(byTable).reduce((sum, list) => sum + list.length, 0) };
}

// What the stand-ins answer while one case runs, and what they were asked.
export function withService(answers, act) {
  const asked = [];
  globalThis.g29Service = {
    cited: () => new Map(Object.entries(answers.cited ?? {})),
    siteMetrics: (sites, window) => {
      asked.push({ siteMetrics: { sites: [...sites], until: window.until ?? null, projectSite: window.projectSite ?? null } });
      const measured = window.until ? answers.measuredBefore ?? {} : answers.measured ?? {};
      return new Map([...sites].filter((site) => measured[site]).map((site) => [site, measured[site]]));
    },
    runWriter: async (writerId, request, context) => {
      asked.push({ runWriter: { writerId, messages: request.messages, maxTokens: request.maxTokens, schema: request.schema,
        signal: request.signal instanceof AbortSignal ? 'AbortSignal' : null, context } });
      if (answers.writerError !== undefined) throw new Error(answers.writerError);
      if (answers.writerThrows !== undefined) throw answers.writerThrows;
      return answers.reply;
    },
    recordEvent: async (event) => {
      asked.push({ recordPinlerEvent: event });
    },
  };
  return act(asked);
}
