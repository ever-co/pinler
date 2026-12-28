// SPDX-License-Identifier: Apache-2.0
// What the old alerts area answers (spec 026): the messages and files of its four channels, the rank comparison, the
// loader of the channels, the routes and the delivery, each written by the old code on made-up input. The parts live in
// tests/record/alerts, because this folder holds only what they write.
import { channelCaseFiles } from '../../record/alerts/channel-cases.mjs';
import { deliveryFiles } from '../../record/alerts/delivery.mjs';
import { openDatabase } from '../../record/alerts/database.mjs';
import { loaderFiles } from '../../record/alerts/loader.mjs';
import { localFileFiles } from '../../record/alerts/local-file.mjs';
import { messageFiles } from '../../record/alerts/messages.mjs';
import { oldCheckFiles } from '../../record/alerts/old-checks.mjs';
import { rankFiles } from '../../record/alerts/rank.mjs';
import { routeFiles } from '../../record/alerts/routes.mjs';
import { onlyThisMachine, withSettings } from '../../record/alerts/stand-ins.mjs';
import { webTextFiles } from '../../record/alerts/web-texts.mjs';

const parts = [messageFiles, channelCaseFiles, localFileFiles, loaderFiles, webTextFiles];
// Delivery claims any due alert of the database, so it runs before the routes leave alerts queued.
const databaseParts = [rankFiles, deliveryFiles, routeFiles];

function readme(counts, version) {
  const rows = Object.entries(counts).map(([name, count]) => '| `' + name + '.json` | ' + count + ' |');
  return ['# What the old alerts area answers', '',
    'Written by `generate.mjs` from the branch `old`; never by hand. `node tests/golden/generate.mjs alerts` writes the files,',
    '`--check` fails when one differs. Each file names the old files it comes from in `from` and says how to read it in `notes`.',
    '', 'A file of cases has `name`, `input` (what the old code got), and `output`, or `error` with the sentence of the old',
    'error. Ids, keys and times that change from run to run are numbered marks such as `<id:3>`; equal values keep equal marks.',
    'Nothing reached another machine while they were written: every outside call of the old code went to a stand-in. The',
    'parts that need a database ran on the shared test PostgreSQL ' + version + ', in a database of their own made from',
    "template0 with locale 'C' and dropped after; the generator refuses a server of another major version.",
    'Where an old read gives rows in no defined order, the file sorts them and its notes say so.',
    '', '| File | Cases |', '|---|---:|', ...rows, ''].join('\n');
}

// The old worker over a database of this lane, with the inbox as its only channel.
async function inboxWorker(tools, database) {
  const { AlertWorker } = await tools.old('apps/api/dist/alert-worker.js');
  const { AlertSinks } = await tools.old('apps/api/dist/alert-sinks.js');
  const sinks = await withSettings({}, () => new AlertSinks());
  return new AlertWorker(database.store, sinks);
}

export default async function writeFiles(given) {
  const written = new Map();
  const tools = { ...given, file: (name, text) => {
    written.set(name, text);
    given.file(name, text);
  } };
  await onlyThisMachine(async () => {
    const counts = {};
    for (const part of parts) Object.assign(counts, await part(tools));
    const database = await openDatabase(tools.oldPath, tools.oldPackage);
    const { version } = database;
    try {
      const worker = await inboxWorker(tools, database);
      for (const part of databaseParts) Object.assign(counts, await part(tools, database, worker));
    } finally {
      await database.close();
    }
    Object.assign(counts, await oldCheckFiles(tools, written));
    tools.file('README.md', readme(counts, version));
  });
}
