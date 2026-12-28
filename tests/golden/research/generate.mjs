// SPDX-License-Identifier: Apache-2.0
// What the old research core answers (spec 024): its rules, the steps of its figures over made-up runs, and its replies.
// The parts live in tests/record/research, because this folder holds only what they write.
import { chatFile } from '../../record/research/chat.mjs';
import { openDatabase, sessionZone } from '../../record/research/database.mjs';
import { edgeScenarios } from '../../record/research/edges.mjs';
import { readersOf, runScenario } from '../../record/research/figures.mjs';
import { oldTestScenarios } from '../../record/research/old-tests.mjs';
import { pureRules } from '../../record/research/pure.mjs';
import { ruleScenarios } from '../../record/research/rules.mjs';
import { seededScenario } from '../../record/research/seeded.mjs';
import { webHelperFiles } from '../../record/research/web.mjs';

function readme(counts, version) {
  const rows = Object.entries(counts).map(([name, count]) => '| `' + name + '.json` | ' + count + ' |');
  return ['# What the old research core answers', '',
    'Written by `generate.mjs` from the branch `old`; never by hand. Each file names the old files it comes from in `from`.', '',
    'Made with `node tests/golden/generate.mjs research` (`--check` for the second run) beside a built checkout of `old`, on',
    'PostgreSQL ' + version + ' at `PINLER_TEST_DATABASE_URL`. Each run creates its own database with locale C (byte order of text),',
    'encoding UTF8 and the time zone ' + sessionZone + ' for every session, and drops it at the end; a server of another major version',
    'is refused. The old SQL orders text by the locale, and the cited pages window counts its days back from `now()` in the',
    'time zone of the session, so across a clock change a day is not always 24 hours. A read with a `zone` in its input ran in',
    'a session of that zone.', '',
    'A file of cases has `name`, `input` (the values the old function got), and `output`, or `error` with the `status` of the',
    'refusal; a case with neither got `undefined` back. Components of the web app are rendered to markup with their props. In `series-written.json` and `stable-json-written.json` the input is the request body as text, as the old route got',
    'it; the old function got what `JSON.parse` made of it, so `3.0`, `1e3` and `-0` stand in the file as a supplier writes them.',
    'A scenario file (`old-*`, `rule-*`, `seeded-*`) is a list of `steps` in order: `projects`, `runs` and `actions` to',
    'store as the old tables kept them, `remove` to delete runs, `moment` to move the clock, and reads with the `input` they',
    'got and the `output` or refusal of the old code. The clock stands at 2026-06-15T12:00:00Z unless a step moves it; no',
    'made-up date lies between that moment and today, because the old SQL takes `current_timestamp` as the end of a window.',
    'A run with `observationsText` was stored with that text as written, so a number such as `3.0` keeps its form. A scenario',
    'with `coverage` holds the counts its generator checked before writing it. A read of `cited-sites` lists the hosts sorted by',
    'their UTF-8 bytes: the old function gives them in no set order, so their order is not part of the old answer.', '',
    'The `web-*` files come from the old web app. `web-chat.json` holds requests to the chat route of a project, with what a',
    'stand-in API and model answered (`api`, `model`), the reply, and the calls the route made in order. A reply that holds half',
    'of an emoji pair (the old find cuts at 100 and 180 UTF-16 code units) is kept as `bodyText`, the text the route sent.', '',
    '| File | Cases or steps |', '|---|---:|', ...rows, ''].join('\n');
}

async function scenarioFiles(tools, scenarios) {
  const database = await openDatabase(tools.oldPath(''));
  const counts = {};
  try {
    const reads = await readersOf(database, tools.old);
    for (const make of scenarios) {
      const scenario = make();
      tools.file(scenario.file + '.json', await runScenario(database, reads, tools.during, scenario));
      counts[scenario.file] = scenario.steps.length;
    }
  } finally {
    await database.close();
  }
  return { counts, version: database.version };
}

export default async function writeFiles(tools) {
  const scenarios = [...oldTestScenarios, ...ruleScenarios, ...edgeScenarios, seededScenario(tools.seeded)];
  const counts = { ...(await pureRules(tools)), ...(await webHelperFiles(tools)), ...(await chatFile(tools)) };
  const stored = await scenarioFiles(tools, scenarios);
  tools.file('README.md', readme({ ...counts, ...stored.counts }, stored.version));
}
