// SPDX-License-Identifier: Apache-2.0
// Starts of the old channel loader (`apps/api/src/alert-sinks.ts`) in a process of its own, so a bundled channel reads
// its settings anew, as at the start of a server. The starts come in a JSON file named by the second argument: for each, the
// settings to set and the questions to ask the loaded channels. Prints what the old loader answered, one line of JSON
// per start. Starts that share a process share the modules already loaded, as `require` keeps them.
//
//   node loader-child.mjs <old checkout> <file of [{"settings":{...},"questions":{"tenants":["main"],"ids":["inbox"]}}]>
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { alertSettings, onlyThisMachine } from './stand-ins.mjs';

const [oldCode, startsFile] = process.argv.slice(2);
const starts = JSON.parse(readFileSync(startsFile, 'utf8'));
createRequire(join(oldCode, 'apps/api/package.json'))('reflect-metadata');
const { AlertSinks } = await import(pathToFileURL(join(oldCode, 'apps/api/dist/alert-sinks.js')).href);

// Without a prototype, a workspace named __proto__ stays a plain member of the answer.
function answers(sinks, questions) {
  const lists = Object.create(null);
  const allowed = Object.create(null);
  const got = Object.create(null);
  for (const tenant of questions.tenants) {
    lists[tenant] = sinks.list(tenant);
    allowed[tenant] = questions.ids.filter((id) => sinks.allowed(tenant, id));
    got[tenant] = questions.ids.filter((id) => sinks.get(tenant, id) !== undefined);
  }
  return { list: lists, allowed, get: got };
}

function startOnce({ settings, questions }) {
  for (const name of alertSettings) delete process.env[name];
  Object.assign(process.env, settings);
  try {
    return { output: answers(new AlertSinks(), questions) };
  } catch (error) {
    return { error: error.constructor.name + ': ' + error.message.split('\nRequire stack:')[0] };
  }
}

const lines = [];
await onlyThisMachine(async () => {
  for (const start of starts) lines.push(JSON.stringify(startOnce(start)));
});
process.stdout.write(lines.join('\n') + '\n');
