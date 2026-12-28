import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { listProviders, loadResearchPacks, resolvePackCheck } from '../dist/index.js';

test('operator JSON extends the catalog with validated, versioned operations', async () => {
  const manifests = listProviders();
  const file = join(await mkdtemp(join(tmpdir(), 'pinler-pack-')), 'pack.json');
  const check = { id: 'store', name: '{{name}} audit', kind: 'page', providerId: 'page-audit', capability: 'audit',
    input: { url: 'https://{{domain}}', maxPages: 1 } };
  const pack = { schemaVersion: 1, id: 'sample-pack', revision: 2, name: 'Store', category: 'industry',
    description: 'Track the shop homepage.', checks: [check] };
  await writeFile(file, JSON.stringify(pack));
  assert.deepEqual(loadResearchPacks(manifests, file).at(-1), pack);
  const resolved = resolvePackCheck(check, { name: 'Shop', domain: 'example.org', language: 'en', market: 'US' });
  assert.equal(resolved.name, 'Shop audit');
  assert.equal(resolved.input.url, 'https://example.org');
  for (const invalid of [
    { ...pack, id: 'retail-discovery' }, { ...pack, schemaVersion: 2 }, { ...pack, category: 'locale' },
    { ...pack, checks: [check,check] }, { ...pack, checks: [{ ...check, capability: 'missing' }] },
    { ...pack, checks: [{ ...check, name: '{{tenantKey}}' }] },
    { ...pack, checks: [{ ...check, input: { maxPages: 'three' } }] },
    { ...pack, checks: [{ ...check, input: { discovery: 'invalid' } }] },
    { ...pack, checks: [{ ...check, providerId: 'serpapi', capability: 'rank', input: {} }] }
  ]) {
    await writeFile(file, JSON.stringify(invalid));
    assert.throws(() => loadResearchPacks(manifests, file));
  }
  assert.throws(() => loadResearchPacks(manifests, 'relative/pack.json'));
});
