// SPDX-License-Identifier: Apache-2.0
// What the old loaders of operator modules did (spec 034): the built old API started with made-up module files named
// in its four settings, and what it answered. The parts live in tests/record/operator-modules, because this folder
// holds only what they write.
import { loadingFiles } from '../../record/operator-modules/loading.mjs';

const node = 'v26.15.0';
const parts = [loadingFiles];

function readme(counts) {
  const rows = Object.entries(counts).map(([name, count]) => '| `' + name + '.jsonl` | ' + count + ' |');
  return ['# What the old loaders of operator modules did', '',
    'Written by `generate.mjs` from the branch `old` with Node ' + node + '; never by hand. `node tests/golden/generate.mjs',
    'operator-modules` writes the files, `--check` fails when one differs. The generator refuses another Node, because the',
    'sentences of a missing file, a syntax error and a top-level await are Node\'s own.', '',
    'Each case starts the built old API (`apps/api/dist/main.js`) with an embedded database in memory, one made-up key for',
    'the workspace `acme-team`, and the settings of the case. The modules are the made-up files of',
    '`tests/record/operator-modules/corpus`; they return made-up values and touch nothing but a notes file in their temp folder.',
    '', 'A line of `loading.jsonl` has `name`, `row` (the row of the table in US1 of the spec), `settings`, `cwd`, then:', '',
    '- `exit`: the exit code of the old API, or `running` when it started and answered;',
    '- `error`: name, code and message of the error that ended it, as Node handed it over (`null` for an exit without one);',
    '- `printed`: the line of standard error that names it, as an operator saw it first;',
    '- `evaluated`: the corpus files in the order they were evaluated (each file writes its name when it runs);',
    '- for a start that answered: `providerIds` in the order of the list, `addedProviders` (those the case added, whole),',
    '  `writers`, `optionalPageRules` (the choices of the audit form), `pageRules` and `recommendationRules` (the two',
    '  registries of the old rules file, in order) and `alertSinks` (the list of a project of `acme-team`).',
    '', 'Places are marks: `<old>` the old checkout, `<corpus>` the corpus folder, `<case>` the temp folder of one start,',
    '`<corpus from providers dist>` and `<corpus from api dist>` the corpus as a relative entry from',
    '`<old>/packages/providers/dist` and `<old>/apps/api/dist`. Inside a marked path every backslash is a slash.',
    '', '| File | Cases |', '|---|---:|', ...rows, ''].join('\n');
}

export default async function writeFiles(tools) {
  if (process.version !== node) throw new Error('These files are written with Node ' + node + ', this is ' + process.version + '.');
  const counts = {};
  for (const part of parts) Object.assign(counts, await part(tools));
  tools.file('README.md', readme(counts));
}
