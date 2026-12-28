// SPDX-License-Identifier: Apache-2.0
// T1005: what the old loader of report definitions (`apps/api/src/report-definitions.ts`) makes of the setting
// `PINLER_REPORT_DEFINITIONS` and the files it names. Each case writes its files as text into a folder of its own, so a
// number such as `1.0` reaches the old `JSON.parse` as written, and gives the setting with `<folder>` for that folder.
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, relative, sep } from 'node:path';

const fixturePath = 'apps/api/test/fixtures/source-availability-report.json';

function definitionText(base, changes) {
  return JSON.stringify({ ...base, ...changes }, null, 2);
}

// Cases as [name, files by name with their text, the setting].
function definitionCases(base) {
  const one = (name, changes, from) => ({ name, from, files: { 'report.json': definitionText(base, changes) }, setting: 'report.json' });
  const raw = (name, text) => ({ name, files: { 'report.json': text }, setting: 'report.json' });
  const oldTest = 'apps/api/test/project-reports.test.mjs:20-24';
  const title = (text) => ({ title: text });
  return [
    one('the definition of the old test', {}, 'apps/api/test/project-reports.test.mjs:29'),
    one('version 2', { version: 2 }, oldTest), one('another capability', { capability: 'all-projects' }, oldTest),
    one('grouping as a list', { groupBy: ['question'] }, oldTest), one('an unknown bucket', { include: ['unknown'] }, oldTest),
    one('no bucket', { include: [] }, oldTest), one('the id of the built-in definition', { id: 'answer-topic-gaps' }, oldTest),
    one('an unknown member', { query: 'other dataset' }, oldTest),
    one('an id of one letter', { id: 'a' }), one('an id of two letters', { id: 'ab' }),
    one('an id of 64 signs', { id: 'a' + 'b'.repeat(63) }), one('an id of 65 signs', { id: 'a' + 'b'.repeat(64) }),
    one('an id with a capital', { id: 'Ab' }), one('an id that starts with a digit', { id: '1ab' }),
    one('an id with an underscore', { id: 'a_b' }), one('an id that ends with a hyphen', { id: 'a-' }),
    one('an id with an accented letter', { id: 'réport' }), one('an id with a line end', { id: 'ab\n' }),
    one('an id that is a number', { id: 5 }),
    one('an empty title', title('')), one('a title of spaces', title('   ')), one('a title of 100 signs', title('x'.repeat(100))),
    one('a title of 101 signs', title('x'.repeat(101))), one('a title of 100 signs with spaces outside', title(' ' + 'x'.repeat(98) + ' ')),
    one('a title of 101 signs with spaces outside', title(' ' + 'x'.repeat(99) + ' ')),
    one('a title of 100 accented letters', title('é'.repeat(100))), one('a title of 101 accented letters', title('é'.repeat(101))),
    one('a title of 50 signs outside the basic plane', title('\u{1F600}'.repeat(50))),
    one('a title of 51 signs outside the basic plane', title('\u{1F600}'.repeat(51))), one('a title that is a number', title(5)),
    one('no title', { title: undefined }),
    one('a description of 500 signs', { description: 'd'.repeat(500) }), one('a description of 501 signs', { description: 'd'.repeat(501) }),
    one('a description with spaces outside', { description: ' Shown as given. ' }), one('an empty description', { description: '' }),
    one('a capability with a space after it', { capability: 'answer-citation-evidence ' }),
    one('grouping by question', { groupBy: 'question' }), one('grouping by engine', { groupBy: 'engine' }),
    one('grouping in capitals', { groupBy: 'Question' }),
    one('all eight buckets', { include: ['competing-no-owned', 'owned-cited', 'other-sources', 'empty-list', 'partial-list', 'missing-list',
      'unattributed', 'no-answer'] }),
    one('a bucket twice', { include: ['owned-cited', 'owned-cited'] }), one('a bucket as text', { include: 'owned-cited' }),
    one('a bucket that is a number', { include: [5] }), one('version as text', { version: '1' }), one('version zero', { version: 0 }),
    raw('version written 1.0', '{"version": 1.0, "id": "written-number", "title": "Written number", "description": "Version as 1.0.", ' +
      '"capability": "answer-citation-evidence", "groupBy": "question", "include": ["owned-cited"]}'),
    raw('version written 1e0', '{"version": 1e0, "id": "written-exponent", "title": "Written exponent", "description": "Version as 1e0.", ' +
      '"capability": "answer-citation-evidence", "groupBy": "question", "include": ["owned-cited"]}'),
    raw('version written -0', '{"version": -0, "id": "written-negative", "title": "Negative zero", "description": "Version as -0.", ' +
      '"capability": "answer-citation-evidence", "groupBy": "question", "include": ["owned-cited"]}'),
    raw('a member named __proto__', '{"version": 1, "id": "proto-member", "title": "Proto", "description": "A member __proto__.", ' +
      '"capability": "answer-citation-evidence", "groupBy": "question", "include": ["owned-cited"], "__proto__": {}}'),
    raw('a list', '[]'), raw('null', 'null'), raw('text', '"report"'), raw('a number', '5'), raw('an empty object', '{}'),
    raw('broken JSON', '{"version": 1,'), raw('an empty file', ''), raw('a byte order mark before the JSON', '﻿' + definitionText(base, {})),
    raw('two refusals in one file: an unknown member and a wrong version', definitionText(base, { version: 2, extra: true })),
    { name: 'no setting', files: {}, setting: undefined }, { name: 'an empty setting', files: {}, setting: '' },
    { name: 'a setting of commas and spaces', files: {}, setting: ' , ,' },
    { name: 'two files with spaces around the names', files: { 'a.json': definitionText(base, { id: 'a-first' }),
      'b.json': definitionText(base, { id: 'b-second' }) }, setting: ' a.json , , b.json ' },
    { name: 'one file twice', files: { 'a.json': definitionText(base, {}) }, setting: 'a.json,a.json' },
    { name: 'two files with one id', files: { 'a.json': definitionText(base, {}), 'b.json': definitionText(base, { title: 'Other' }) },
      setting: 'a.json,b.json' },
    { name: 'a missing file', files: {}, setting: 'missing.json' },
    { name: 'a folder in place of a file', files: {}, folders: ['folder.json'], setting: 'folder.json' },
    { name: 'two refusals at once: a missing file before a broken one', files: { 'b.json': '{' }, setting: 'missing.json,b.json' },
    { name: 'two refusals at once: a broken file before a duplicate', files: { 'a.json': '{', 'b.json': definitionText(base, {}) },
      setting: 'a.json,b.json,b.json' },
    { name: 'a path relative to the working folder', files: { 'report.json': definitionText(base, {}) }, setting: 'report.json',
      relative: true },
  ];
}

// The setting with the folder of the case in place of `<folder>`, as an absolute path or relative to the working folder.
function settingFor(setting, folder, isRelative) {
  if (setting === undefined) return undefined;
  const base = isRelative ? relative(process.cwd(), folder) : folder;
  return setting.split(',').map((part) => {
    const name = part.trim();
    if (!name) return part;
    return part.replace(name, join(base, name));
  }).join(',');
}

function hideFolder(message, folder) {
  const shown = message.replaceAll(folder + sep, '<folder>/').replaceAll(folder, '<folder>');
  return shown.replaceAll(relative(process.cwd(), folder) + sep, '<folder>/');
}

async function caseAnswer(loadReports, item, root) {
  const folder = await mkdtemp(join(root, 'case-'));
  for (const [name, text] of Object.entries(item.files)) await writeFile(join(folder, name), text);
  for (const name of item.folders ?? []) await mkdir(join(folder, name));
  try {
    return { output: [...loadReports(settingFor(item.setting, folder, item.relative)).values()] };
  } catch (error) {
    return { error: hideFolder(error.message, folder) };
  }
}

export async function definitionFile(tools) {
  const { loadReports } = await tools.old('apps/api/dist/report-definitions.js');
  const base = JSON.parse(await (await import('node:fs/promises')).readFile(tools.oldPath(fixturePath), 'utf8'));
  const root = await mkdtemp(join(tmpdir(), 'g27-definitions-'));
  const lines = [];
  try {
    for (const item of definitionCases(base)) {
      const answer = await caseAnswer(loadReports, item, root);
      const input = { name: item.name, ...(item.from ? { from: item.from } : {}), files: item.files, setting: item.setting ?? null,
        ...(item.folders ? { folders: item.folders } : {}), ...(item.relative ? { relative: true } : {}) };
      lines.push(JSON.stringify({ input: [input], ...answer }));
    }
  } finally {
    await rm(root, { recursive: true, force: true });
  }
  tools.file('definitions.json', '{\n"from": ["apps/api/src/report-definitions.ts"],\n"cases": [\n' + lines.join(',\n') + '\n]\n}\n');
  return { definitions: lines.length };
}
