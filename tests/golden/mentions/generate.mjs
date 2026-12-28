// SPDX-License-Identifier: Apache-2.0
// What the old mentions code answers (spec 030), one file per old function, for the Rust lane to be held to. Each file
// first carries the questions the old unit tests asked, with the name of the test, then made-up questions. The helpers
// and the made-up data are in `tests/record/mentions`; this folder holds only what they write.
import { citedPageRoutes, citedPageSites, demoRoutes } from '../../record/mentions/api-cited-pages.mjs';
import { questionRoutes } from '../../record/mentions/api-questions.mjs';
import { caseBook, kebab, sourceOf } from '../../record/mentions/book.mjs';
import { limitRules } from '../../record/mentions/limits.mjs';
import { serverVersion, startOldApp } from '../../record/mentions/old-app.mjs';
import { recordOldTest } from '../../record/mentions/old-tests.mjs';
import { pageRules, providerSources, providersIndex } from '../../record/mentions/pages.mjs';
import { promptRules } from '../../record/mentions/prompts.mjs';
import { pitchRules } from '../../record/mentions/rules-pitches.mjs';
import { prospectRules } from '../../record/mentions/rules-prospects.mjs';
import { pageIdDatabase, questionRules } from '../../record/mentions/rules-questions.mjs';
import { threadRules } from '../../record/mentions/rules-threads.mjs';

// The old unit tests that ask the functions directly, and the functions of each that are ours. The other old tests of
// mentions go through the API and are recorded in `tests/golden/api`.
const oldTests = [
  ['apps/api/test/buyer-questions.test.mjs', null],
  ['apps/api/test/prospects.test.mjs', null],
  ['apps/api/test/pitches.test.mjs', null],
  ['apps/api/test/outreach.test.mjs', null],
  ['packages/providers/test/contact-points.test.mjs', null],
  ['packages/providers/test/story-reader.test.mjs', ['visibleText']],
];

function sourceOfCall(module, name) {
  if (module === providersIndex) return providerSources[name];
  return sourceOf(module);
}

async function carryOldTests(oldPath, book) {
  let count = 0;
  for (const [testFile, only] of oldTests) {
    for (const { name, calls } of await recordOldTest(oldPath(''), testFile)) {
      const seen = new Set();
      for (const { module, function: called, input, output, error } of calls) {
        const ours = only === null || only.includes(called);
        const key = called + JSON.stringify(input);
        if (!ours || seen.has(key)) continue;
        seen.add(key);
        book.add(kebab(called), sourceOfCall(module, called), { test: testFile + ': ' + name, input, output, error });
        count += 1;
      }
    }
  }
  return count;
}

function readme(counts, carried) {
  const rows = Object.entries(counts).sort().map(([name, count]) => '| `' + name + '.json` | ' + count + ' |');
  const total = Object.values(counts).reduce((sum, count) => sum + count, 0);
  return ['# What the old mentions code answers', '',
    'Written by `generate.mjs` from the branch `old`; never by hand. `node tests/golden/generate.mjs mentions` writes the files,',
    '`--check` fails when one differs. Each file names the old files it comes from in `from`.', '',
    'A file holds `cases`: `input` is the list of values the old function got, then `output`, or `error` with the sentence of',
    'the refusal. `test` names the old unit test that asked the question (' + carried + ' cases), `note` says what a made-up case',
    'is about. Dates are written as ISO text; where the old function took a date, the note says which value is the clock.', '',
    'Some files ask a function through a small adapter, said in its note: `request-checks.json` sends a body through the old',
    'validation pipe of `dto.ts` and keeps `accepted` (\"as sent\" when the pipe changed nothing) or the `status` and body of',
    'the refusal; `page-id.json` runs the old SQL that makes the id of a cited page on the old embedded database;',
    '`outreach-notices.json` writes down the run each record inserts; `placement-check-hours.json` sets the setting first;',
    '`failure-message.json` makes the error from its kind. Files ending in `-limits` or `-names` hold constants.', '',
    'In `request-checks.json` the body is JSON text, so a number stands as it was written (`5.0`, `1e3`, `-0`) and is read',
    'by `JSON.parse` as in the old server. Every list in these files is in the order the old function gives it; none comes',
    'from a database. The page ids were made on PostgreSQL ' + pageIdDatabase.version + ' (' + pageIdDatabase.package + '),',
    'encoding ' + pageIdDatabase.encoding + ', collation ' + pageIdDatabase.collation + '; the generator refuses another.', '',
    '## Recorded answers of the old API', '',
    'Files starting with `api-` hold what the old server answered, one case per request in the order they were sent, on one',
    'world built by the cases marked `setup` (a project, a profile, a captured answer, the research queue worked once). A',
    'replay applies each setup case in its turn, by any means, and compares the others. `input` is the request: `name`, `at`',
    '(the clock of the server and of its database), `method`, `path`, `query`, `as` (the key: `alpha` or `beta`, two',
    'workspaces, or `null` for none) and `body` or `bodyText` (sent as written). `output` is the status and body.',
    'Ids the server made read `<id:N>`, numbered in the order the file first shows them; an id written out is made up.',
    'The pages the server reads are in `api-pages.exchanges.json`, in the form of the stand-in\'s exchanges; the old',
    'server asks for them by path, so no two share one; a page that is not among them is a read that fails. Lists come in',
    'the order of the old SQL, whose ties end on the address; the questions of a cited page are the first ten of them',
    'sorted by the database (`array_agg(distinct ...)`, so by bytes here). The answers were recorded on PostgreSQL',
    serverVersion + ' in a database made with `template template0 locale \'C\' encoding \'UTF8\'`; the generator refuses',
    'another version.',
    'Where two requests were sent at once (`two confirms at once`) the case keeps only what does not depend on which won.', '',
    '| File | Cases |', '|---|---:|', ...rows, '| all | ' + total + ' |', ''].join('\n');
}

// The old API, once as a workspace and once in demo mode. The cited pages come first, so the research queue works only
// captured answers: no schedule of the questions is due yet.
async function recordRoutes(tools, book) {
  const bench = await startOldApp(tools, { label: 'routes', pages: citedPageSites });
  try {
    await citedPageRoutes(bench, book);
    await questionRoutes(bench, book);
  } finally {
    await bench.close();
  }
  const demo = await startOldApp(tools, { label: 'demo', demo: true });
  try {
    await demoRoutes(demo, book);
  } finally {
    await demo.close();
  }
}

export default async function generate(tools) {
  const book = caseBook();
  const carried = await carryOldTests(tools.oldPath, book);
  await questionRules(tools, book);
  await prospectRules(tools, book);
  await pitchRules(tools, book);
  await threadRules(tools, book);
  await promptRules(tools, book);
  await pageRules(tools, book);
  await limitRules(tools, book);
  await recordRoutes(tools, book);
  const counts = book.write(tools.file);
  tools.file('api-pages.exchanges.json', JSON.stringify({ about: 'The pages the old server read for the recorded answers of '
    + 'mentions. The old reader asks for each by its path and query.', exchanges: citedPageSites }, null, 2) + '\n');
  tools.file('README.md', readme(counts, carried));
}
