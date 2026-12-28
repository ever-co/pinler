// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { checkLedger } from './check-port-ledger.mjs';
import { tables } from './port-ledger.mjs';

const none = Object.fromEntries(Object.keys(tables).map((table) => [table, { rows: 0 }]));
const firstLines = {
  files: 'file,kind,lines,named_in',
  operations: 'method,path,operation,tag,access,file',
  tools: 'tool,file,line',
  pages: 'address,part,file',
  sections: 'section,label,address',
  jobs: 'name,how,every,file,line',
  texts: 'place,text,file,line',
  limits: 'kind,name,value,file,line',
  settings: 'key,used_in,source,only_tests',
  columns: 'table,column,type,line,file',
  tests: 'file,line,case',
};

// A small repository where every row holds. A case changes one thing in it.
const sound = {
  'port/files.csv': 'src/main.ts,source,10,021,021,not needed,,the framework starts the process itself',
  'port/operations.csv': 'GET,/v1/projects/{id},getProject,Projects,key,a.ts,021,ported,crates/api/src/lib.rs,crates/api/tests/projects.rs::reads a project',
  'port/tools.csv': 'get_project,a.ts,1,021,ported,crates/api/src/lib.rs,crates/api/tests/projects.rs',
  'port/settings.csv': 'PINLER_PORT,1,a.ts,,021,ported,crates/api/src/lib.rs,crates/api/tests/projects.rs',
  'port/texts.csv': 'server,"Say ""yes"" to {…} of them.",a.ts,1,021,ported,crates/api/src/lib.rs,crates/api/tests/projects.rs',
  'port/limits.csv': 'limit,pageSize,20,a.ts,1,021,replaced,crates/api/src/lib.rs,crates/api/tests/projects.rs | The list is read in pages now.',
  'port/jobs.csv': 'Sweep,setInterval,1000,a.ts,1,021,open,,',
  'crates/api/src/lib.rs': 'const PORT: &str = "PINLER_PORT"; let text = "Say \\"yes\\" \\\n    to {count} of them.";',
  'crates/api/tests/projects.rs': '// reads a project',
  'contracts/openapi/pinler-api.v1.json': JSON.stringify({ paths: { '/v1/projects/{project_id}': { get: {} } } }),
  'contracts/tools/names.json': JSON.stringify({ present: ['get_project'], to_come: [] }),
};

async function repository(t, changes = {}) {
  const root = await mkdtemp(join(tmpdir(), 'pinler-ledger-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  const files = { ...Object.fromEntries(Object.keys(firstLines).map((table) => ['port/' + table + '.csv', ''])), ...sound, ...changes };
  for (const [path, content] of Object.entries(files)) {
    if (content === null) continue;
    const table = /^port\/(\w+)\.csv$/.exec(path)?.[1];
    const text = table ? [firstLines[table] + ',owner,status,target,proof', content].filter(Boolean).join('\n') + '\n' : content;
    await mkdir(dirname(join(root, path)), { recursive: true });
    await writeFile(join(root, path), text);
  }
  return root;
}

test('a ledger whose claims are all true holds', async (t) => {
  assert.deepEqual(await checkLedger(await repository(t), none), []);
});

const planted = {
  'a row without an owner': [{ 'port/jobs.csv': 'Sweep,setInterval,1000,a.ts,1,,open,,' }, /Sweep has no owner/],
  'an unknown status': [{ 'port/jobs.csv': 'Sweep,setInterval,1000,a.ts,1,021,done,,' }, /unknown status: "done"/],
  'a closed row without a target': [{ 'port/jobs.csv': 'Sweep,setInterval,1000,a.ts,1,021,ported,,crates/api/tests/projects.rs' }, /has no target/],
  'a target that does not exist': [{ 'port/jobs.csv': 'Sweep,setInterval,1000,a.ts,1,021,ported,crates/gone.rs,crates/api/tests/projects.rs' },
    /target that does not exist: crates\/gone\.rs/],
  'a closed row without a test': [{ 'port/jobs.csv': 'Sweep,setInterval,1000,a.ts,1,021,ported,crates/api/src/lib.rs,' }, /has no test/],
  'a test that does not exist': [{ 'port/jobs.csv': 'Sweep,setInterval,1000,a.ts,1,021,ported,crates/api/src/lib.rs,crates/gone.rs' },
    /test that does not exist: crates\/gone\.rs/],
  'a case its test file does not have': [{ 'crates/api/tests/projects.rs': '// something else' }, /case that is not in/],
  'a replaced row without a sentence': [{ 'port/limits.csv': 'limit,pageSize,20,a.ts,1,021,replaced,crates/api/src/lib.rs,crates/api/tests/projects.rs' },
    /pageSize is replaced and says nowhere how/],
  'a row not needed without a sentence': [{ 'port/files.csv': 'src/main.ts,source,10,021,021,not needed,,gone' }, /says nowhere why/],
  'an operation the new server does not have': [{ 'contracts/openapi/pinler-api.v1.json': '{"paths":{}}' }, /^port\/operations\.csv: GET \/v1\/projects\/\{id\} is closed and not in/],
  'a browser test that still waits': [{ 'crates/api/tests/projects.rs': '// Waits for spec 021.\n// reads a project' },
    /still waits for spec 021: crates\/api\/tests\/projects\.rs/],
  'a closed operation before there is a server': [{ 'contracts/openapi/pinler-api.v1.json': null }, /does not exist/],
  'a tool the new list does not have': [{ 'contracts/tools/names.json': '{"present":["get_projects"],"to_come":[]}' }, /get_project is closed and not among/],
  'a closed tool that is still to come': [{ 'contracts/tools/names.json': '{"present":[],"to_come":["get_project"]}' }, /get_project is closed and not among/],
  'a setting the new code does not have': [{ 'crates/api/src/lib.rs': 'let text = "Say \\"yes\\" to {count} of them.";' },
    /^port\/settings\.csv: PINLER_PORT is closed and its name is in no target file$/],
  'a built name a new scan dropped': [{ 'port/built/settings.csv': 'key,used_in,source,only_tests,owner,built_at,why\n'
    + 'PINLER_AUTH_GOOGLE_CLIENT_ID,1,a.ts,,021,a.ts:4,a prefix and the name of each provider\n' },
  /^port\/settings\.csv: PINLER_AUTH_GOOGLE_CLIENT_ID is missing; a\.ts:4 builds it/m],
  'a text the new code words differently': [{ 'crates/api/src/lib.rs': 'const PORT: &str = "PINLER_PORT"; // Say yes to some of them.' },
    /^port\/texts\.csv: "Say "yes" to \{…\} of them\." is closed and its words are in no target file$/],
};

for (const [name, [changes, expected]] of Object.entries(planted)) {
  test('refuses ' + name, async (t) => {
    const problems = await checkLedger(await repository(t, changes), none);
    assert.match(problems.join('\n'), expected);
  });
}

test('refuses a table that lost a row of the old code', async (t) => {
  const problems = await checkLedger(await repository(t), { ...none, jobs: { rows: 2 } });
  assert.deepEqual(problems, ['port/jobs.csv has 1 rows, the old code has 2']);
});
