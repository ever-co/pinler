import { createHash } from 'node:crypto';
import { posix } from 'node:path';

export const manifestName = 'SOURCE-MANIFEST.json';
export const archivePath = 'apps/web/public/source/ever-pinler-source.tar.gz';
const rootFiles = [
  '.dockerignore', '.gitignore', '.nvmrc', 'Dockerfile', 'LICENSE', 'NOTICE', 'CREDITS.md',
  '.specify/UPSTREAM-LICENSE', 'README.md', 'compose.yaml',
  'package.json', 'pnpm-lock.yaml', 'pnpm-workspace.yaml', 'turbo.json',
  'catalog/pinler-catalog.json.zst', 'catalog/lock.json', 'catalog/legacy-destinations.json'
];
const directories = ['apps/api', 'apps/mcp', 'apps/web', 'docs', 'packages/plugin-sdk', 'packages/providers',
  'packages/destinations', 'packages/plugins', 'scripts', 'LICENSES', 'third-party/package-notices'];
export const sourceRoots = [...rootFiles, ...directories];
const required = [...rootFiles, 'apps/api/package.json', 'apps/mcp/package.json', 'apps/web/package.json',
  'apps/api/migrations/meta/_journal.json', 'packages/plugin-sdk/package.json', 'packages/providers/package.json',
  'packages/destinations/package.json', 'LICENSES/CC-BY-SA-4.0-destinations.txt',
  'LICENSES/Apache-2.0.txt', 'LICENSES/MIT-validator.js.txt', 'LICENSES/MIT-micromark.txt', 'LICENSES/MIT-pulldown-cmark.txt',
  'scripts/redistribution-context.mjs', 'scripts/source-files.mjs', 'scripts/prepare-source-offer.mjs',
  'scripts/prepare-redistribution.sh', 'scripts/image-notices.mjs'];

export function isSourcePath(name) {
  if (rootFiles.includes(name) || name === 'scripts/cli/install.ps1') return true;
  if (typeof name !== 'string' || !directories.some(dir => name.startsWith(dir + '/'))) return false;
  if (/[\\:\x00-\x1f\x7f]/.test(name) || name.startsWith('apps/web/public/source/')) return false;
  const parts = name.split('/');
  const file = parts.pop();
  if (parts.some(part => !/^[A-Za-z0-9_()[\].-]+$/.test(part) || part.startsWith('.') ||
    ['node_modules', 'dist', 'build', 'coverage', 'test-results', 'playwright-report', 'data', 'secrets'].includes(part))) return false;
  if (file === '.gitignore' || file === 'LICENSE' || (name === 'third-party/package-notices/.gitattributes')) return true;
  if (name.startsWith('third-party/package-notices/texts/')) {
    return /^third-party\/package-notices\/texts\/[a-f0-9]{64}\.txt$/.test(name);
  }
  if (/(?:^|[-_.])(?:credentials?|secrets?|tokens?|backup|dump|private-key|service-account)(?:[-_.]|$)/i.test(file) &&
      /\.(?:json|ya?ml|txt|sql)$/i.test(file)) return false;
  return /^[A-Za-z0-9_()[\]-][A-Za-z0-9_()[\].-]*$/.test(file) &&
    /^(?:\.ts|\.tsx|\.js|\.jsx|\.css|\.mjs|\.cjs|\.json|\.sql|\.md|\.sh|\.py|\.svg|\.yaml|\.yml|\.txt)$/.test(posix.extname(file));
}

export function validateManifest(value) {
  const sha = /^[0-9a-f]{40}$/;
  if (value?.version !== 1 || !sha.test(value.commit) || !sha.test(value.tree) ||
    !Array.isArray(value.files) || value.files.length > 20000) throw Error('Invalid source manifest header.');
  let previous = '';
  const names = new Set();
  for (const item of value.files) {
    if (!isSourcePath(item?.path) || item.path <= previous || !sha.test(item.blob) ||
      !['100644', '100755'].includes(item.mode)) throw Error('Invalid source manifest file: ' + item?.path);
    names.add(item.path);
    previous = item.path;
  }
  for (const name of required) if (!names.has(name)) throw Error('Missing required source file: ' + name);
  return { version: 1, commit: value.commit, tree: value.tree, files: value.files.map(({ path, mode, blob }) => ({ path, mode, blob })) };
}

export function gitBlob(bytes) {
  return createHash('sha1').update('blob ' + bytes.length + '\0').update(bytes).digest('hex');
}
