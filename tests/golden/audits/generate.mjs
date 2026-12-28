// SPDX-License-Identifier: Apache-2.0
// What the old code of audits answers (spec 027): the record of each stored audit, the comparison of two, the campaign
// counts, the scope rule, and the three routes. The parts live in tests/record/audits; this folder holds only what they
// write. The old API runs in this process over a database of its own on the shared test server, dropped at the end.
import { archiveFiles } from '../../record/audits/archives.mjs';
import { serverVersion, startOldApp } from '../../record/audits/old-app.mjs';
import { routeFiles } from '../../record/audits/routes.mjs';
import { scopeFiles } from '../../record/audits/scope.mjs';

function readme(counts) {
  const rows = Object.entries(counts).map(([name, count]) => '| `' + name + '.json` | ' + count + ' |');
  return ['# What the old code of audits answers', '',
    'Written by `generate.mjs` from the branch `old`; never by hand. Each file names the old files it comes from in `from`.', '',
    'The old API ran over PostgreSQL ' + serverVersion + ', in a database made from `template0` with the locale `C`, the',
    'encoding UTF8 and the time zone UTC (the old tests ran over PGlite, whose zone is UTC); the generator refuses another',
    'server version. In another zone the run of the year 1 reads as null; in UTC the old code reads it as the year 2001.',
    'Every list in these files is in the order the old code gives it (by time and id, by address, by first sight); none',
    'had to be sorted afterwards. A route case that is meant to show rows stops the generator when it shows none.', '',
    'A run is written as the old table `research_runs` kept it. `inputText` is the input as it was written into the table',
    'when its form matters (a number such as `2.0` or `1e1`); `input` is the same value read back. Ids are made from names,',
    'so the same run has the same id in every file and every run of the generator.', '',
    '- `archives.json`: the hand-made runs of one project, and what `auditRecord` made of each: the `summary` the routes answer',
    '  and the `pages` with their checks and findings in the order the old code keeps them.',
    '- `comparisons.json`: pairs of those runs by id; `output` holds what the comparison route answers without its refusals',
    '  (both summaries, `totalPages`, every page), the campaign counts of the pair (`campaign`), the campaign item of the',
    '  later run (`item`) and whether the two have the same scope (`sameScope`).',
    '- `archives-*.json`: the audits of the demo data and of the old API tests, with their projects and runs, then the record',
    '  of each and the comparisons of the pairs the old test or the demo compares.',
    '- `scope-addresses.json`: 2,000 addresses and the normal form the old code gives each, or null (`urlFor`).',
    '- `scope-inputs.json`: inputs of a run with the series and the domain of its project; `selected` is what the old SQL',
    '  selection reads from the input (texts as PostgreSQL gives them, `validTypes` of the campaign), `scope` the scope of',
    '  the audit, `recordedCampaignScope` whether it may anchor a campaign. The cases named `limit ...` are the table of',
    '  numbers of the recorded limit.',
    '- `scope-same.json`: two inputs with their series, and whether the old code calls their scopes the same.',
    '- `routes-world.json`: projects and runs of the route cases beside those of the old tests, among them a campaign of 300',
    '  audits for acceptance 7.',
    '- `routes-history.json`, `routes-comparison.json`, `routes-campaign.json`: requests to the three routes (`path`, `query`,',
    '  `as` names the workspace of the operator key, null for none) and the answer: `status`, `cache` (the `Cache-Control`',
    '  header, null when there is none) and `body`. A case from an old test names its lines in `from`.', '',
    '| File | Cases |', '|---|---:|', ...rows, ''].join('\n');
}

export default async function writeFiles(tools) {
  const session = await startOldApp(tools, { label: 'audits' });
  let counts;
  try {
    const archives = await archiveFiles(tools, session);
    const scope = await scopeFiles(tools, session);
    const routes = await routeFiles(tools, session, archives.stored);
    counts = { ...archives.counts, ...scope, ...routes };
  } finally {
    await session.close();
  }
  tools.file('README.md', readme(counts));
}
