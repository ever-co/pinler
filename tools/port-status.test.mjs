// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { tables } from './port-ledger.mjs';
import { pageProblems, statusPage } from './port-status.mjs';

test('the status page counts rows per kind and open rows per part', async (t) => {
  const root = await mkdtemp(join(tmpdir(), 'pinler-status-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  await mkdir(join(root, 'port'));
  for (const table of Object.keys(tables)) {
    const rows = table === 'jobs' ? ['Sweep,021,open,,', 'Digest,021,ported,a.rs,b.rs', 'Alerts,026,not needed,,the host does it'] : [];
    await writeFile(join(root, 'port', table + '.csv'), ['name,owner,status,target,proof', ...rows].join('\n') + '\n');
  }
  const tests = join(root, 'apps/app/e2e/integrated');
  await mkdir(tests, { recursive: true });
  await writeFile(join(tests, 'alerts.spec.ts'), '// SPDX\n// Waits for spec 026.\ntest();\n');
  await writeFile(join(tests, 'team.spec.mjs'), '// SPDX\ntest();\n');
  const page = await statusPage(root);
  assert.match(page, /^1 of 3 rows are open\.$/m);
  assert.match(page, /^\| Jobs \| 3 \| 1 \| 1 \| 0 \| 1 \|$/m);
  assert.match(page, /^\| 021 \| 1 of 2 \|/m);
  assert.match(page, /^\| 026 \| 0 of 1 \|/m);
  assert.match(page, /^### 021\n\n\*\*Jobs:\*\* `Sweep`$/m);
  assert.doesNotMatch(page, /### 026/);
  assert.match(page, /^\| 026 \| 1 \| `apps\/app\/e2e\/integrated\/alerts\.spec\.ts` \|$/m);
  assert.doesNotMatch(page, /team\.spec/);
  await mkdir(join(root, 'docs'));
  await writeFile(join(root, 'docs/port-status.md'), page);
  assert.deepEqual(await pageProblems(root), []);
  await writeFile(join(root, 'docs/port-status.md'), page.replace('1 of 3 rows', '0 of 3 rows'));
  assert.match((await pageProblems(root))[0], /is not what the ledger says/);
});
