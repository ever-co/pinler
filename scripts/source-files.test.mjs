import assert from 'node:assert/strict';
import { test } from 'node:test';
import { gitBlob, isSourcePath, validateManifest } from './source-files.mjs';

test('redistribution accepts first-party build inputs and approved notice texts', () => {
  for (const file of ['.dockerignore', 'Dockerfile', 'scripts/source-files.mjs',
    'catalog/pinler-catalog.json.zst', 'catalog/lock.json', 'catalog/legacy-destinations.json',
    'apps/api/migrations/meta/_journal.json', 'apps/web/src/app/[[...path]]/page.tsx',
    'packages/destinations/package.json', 'LICENSES/CC-BY-SA-4.0-destinations.txt', 'scripts/cli/install.ps1',
    'LICENSES/MIT-validator.js.txt', 'CREDITS.md', 'NOTICE', '.specify/UPSTREAM-LICENSE',
    'packages/plugins/alert-file/LICENSE', 'third-party/package-notices/texts/' + 'a'.repeat(64) + '.txt']) {
    assert.equal(isSourcePath(file), true, file);
  }
});

test('redistribution rejects private, generated, unsafe and unreviewed locations', () => {
  for (const file of ['.env', '.git/config', '.github/workflows/test.yml', 'apps/docs/package.json',
    'apps/api/.env.test', 'apps/api/.config/tenant.json', 'apps/api/config/credentials.json',
    'apps/web/public/source/nested.txt', 'apps/web/public/private-key.pem',
    'packages/providers/secrets/key.json', 'apps/api/backups/dump.sql', 'apps/web/.next/compiled.js',
    'apps/api/node_modules/test/index.js', 'apps/api/../private.js', 'apps/api/safe\\evil.js',
    'apps/api//file.ts', 'apps/api/file.json:alternate', 'apps/api/file.ts\n', '/apps/api/file.sql',
    'catalog/unreviewed.json.zst', 'catalog/tokens.json', 'scripts/unreviewed.ps1', '.specify/init-options.json', 'third-party/package-notices/texts/unreviewed.txt']) {
    assert.equal(isSourcePath(file), false, file);
  }
});

test('manifest checks modes, sort order, blob identity and required files', () => {
  const sha = 'a'.repeat(40);
  const file = { path: 'Dockerfile', mode: '100644', blob: sha };
  const base = { version: 1, commit: sha, tree: sha };
  assert.throws(() => validateManifest({ ...base, files: [{ ...file, mode: '120000' }] }), /Invalid source manifest file/);
  assert.throws(() => validateManifest({ ...base, files: [file, file] }), /Invalid source manifest file/);
  assert.throws(() => validateManifest({ ...base, files: [{ ...file, blob: '123' }] }), /Invalid source manifest file/);
  assert.throws(() => validateManifest({ ...base, files: [file] }), /Missing required source file/);
  assert.equal(gitBlob(Buffer.from('test content\n')), 'd670460b4b4aece5915caf5c68d12f560a9fe3e4');
});

test('the source offer carries the playbook credits and links to the catalog guide', async () => {
  const { readFile } = await import('node:fs/promises');
  const read = path => readFile(new URL('../' + path, import.meta.url), 'utf8');
  const notice = await read('LICENSES/CC-BY-SA-4.0-destinations.txt');
  assert.ok(notice.includes('https://creativecommons.org/licenses/by-sa/4.0/legalcode'));
  assert.ok(notice.includes('/destinations/ATTRIBUTION.md'));
  assert.ok((await read('NOTICE')).includes('LICENSES/CC-BY-SA-4.0-destinations.txt'));
  assert.ok((await read('CONTRIBUTING.md')).includes('https://github.com/ever-co/pinler-catalog'));
});
