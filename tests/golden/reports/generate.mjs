// SPDX-License-Identifier: Apache-2.0
// What the old code of reports answers (spec 027): the loader of report definitions, the two project report routes and
// the group keys. The parts live in tests/record/reports; this folder holds only what they write. The old API runs in this
// process over a database of its own on the shared test server, dropped at the end.
import { insertProject, insertRun, serverVersion, startOldApp } from '../../record/audits/old-app.mjs';
import { agencyKeys } from '../../record/reports/agency.mjs';
import { agencyFiles } from '../../record/reports/agency-files.mjs';
import { definitionFile } from '../../record/reports/definitions.mjs';
import { projectRouteFiles } from '../../record/reports/project-routes.mjs';
import { projectReportWorld, storeWorld } from '../../record/reports/project-world.mjs';

const fixturePath = 'apps/api/test/fixtures/source-availability-report.json';

function readme(counts) {
  const rows = Object.entries(counts).map(([name, count]) => '| `' + name + '.json` | ' + count + ' |');
  return ['# What the old code of reports answers', '',
    'Written by `generate.mjs` from the branch `old`; never by hand. Each file names the old files it comes from in `from`.', '',
    'The old API ran over PostgreSQL ' + serverVersion + ', in a database made from `template0` with the locale `C`, the',
    'encoding UTF8 and the time zone UTC (the old tests ran over PGlite, whose zone is UTC); the generator refuses another',
    'server version. It installs one definition, the file of the old test (`' + fixturePath + '`).',
    'Every list is in the order the old code gives it; none had to be sorted afterwards. A read that is meant to show',
    'definitions or groups stops the generator when it shows none.', '',
    '- `definitions.json`: what the old loader makes of the setting `PINLER_REPORT_DEFINITIONS` and its files: the',
    '  definitions in the order of the map, or the sentence it stops with. Files are given as text, so `1.0` stands as',
    '  written. `<folder>` is the folder of the case; a missing file or a folder answers with the sentence of the system.',
    '- `reports-world.json`: projects and stored answers. Captures of the answer collector were made by the old provider;',
    '  rows of a recorded search surface are written by hand, as the old test does. Ids are made from names.',
    '- `routes-reports.json`: requests to the two routes (`path`, `query`, `as` names the workspace of the operator key,',
    '  null for none) and the answer: `status`, `cache` (the `Cache-Control` header) and `body`. A case from the old test',
    '  names its lines in `from`. The cases run in their order: the one with `before` moves the project `observed gaps` to',
    '  the workspace beta first, and the project goes back to alpha after the four cases of the old test that follow.',
    '  `recordedAt` is the one time with microseconds and `+00:00`, in the form PostgreSQL prints it (no trailing zeros).',
    '- `group-keys.json`: the 300 groups of the project `keys` in the order of the route; `input` is the question and the',
    '  engine as the route groups them, with `sent` as they were stored, and `output` the key PostgreSQL computed.',
    '- `more-definitions.json`: the old service built with seven definitions (`setting`, `definitions`): the order of the',
    '  list, and all eight buckets grouped both ways. `limit`, `offset`, `evidenceLimit` and `evidenceOffset` are the',
    '  query texts the route would pass.',
    '- `agency-world.json`: the projects and captures of the agency scenario, each workspace named after its operator key.',
    '- `agency-scenario.json`: the agency routes as one scenario, in order: the old test by its lines, then each row of the',
    '  invitations, approvals, sources and the link at its edges. `at` is the moment of the request (the clock of the',
    '  database and of the handlers); two cases with `atOnce` were sent together. Ids of reports and approvals and the codes',
    '  are random in the old code, so they stand as `<report:n>`, `<approval:n>`, `<invite:n>` and `<share:n>`, numbered as',
    '  they first appear; `:upper` is the same value in capitals. A case with `move` changes the workspace of a project, a',
    '  case with `stored` shows what the table keeps. Twenty-one approvals at one moment show only the count of each status,',
    '  since which one loses is chance. `privateWords` holds what no summary may contain; the generator stops if one does.',
    '',
    '| File | Cases |', '|---|---:|', ...rows, ''].join('\n');
}

export default async function writeFiles(tools) {
  const counts = await definitionFile(tools);
  const world = await projectReportWorld(tools);
  tools.file('reports-world.json', JSON.stringify(world, null, 1) + '\n');
  const session = await startOldApp(tools, { label: 'reports', settings: { PINLER_REPORT_DEFINITIONS: tools.oldPath(fixturePath) },
    keys: agencyKeys });
  try {
    const ids = await storeWorld(session, world, { insertProject, insertRun });
    const { routeCount: _, ...routes } = await projectRouteFiles(tools, session, ids, world);
    Object.assign(counts, routes, await agencyFiles(tools, session));
  } finally {
    await session.close();
  }
  tools.file('README.md', readme(counts));
}
