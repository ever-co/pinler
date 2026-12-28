import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { manifestName, sourceRoots, validateManifest } from './source-files.mjs';

const args = process.argv.slice(2);
if (args.length && !(args.length === 2 && args[0] === '--output')) {
  throw Error('Usage: node scripts/redistribution-context.mjs [--output context.tar]');
}
function git(...args) {
  return execFileSync('git', args, { encoding: 'utf8', maxBuffer: 12 * 1024 * 1024 });
}
const commit = git('rev-parse', '--verify', 'HEAD^{commit}').trim();
const tree = git('rev-parse', commit + '^{tree}').trim();
const records = git('ls-tree', '-rz', '--full-tree', commit, '--', ...sourceRoots).split('\0').filter(Boolean);
const files = records.map(record => {
  const match = /^(100644|100755) blob ([0-9a-f]{40})\t(.+)$/.exec(record);
  if (!match) throw Error('Only regular tracked files can be included in the distribution.');
  return { path: match[3], mode: match[1], blob: match[2] };
}).sort((a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
const manifest = validateManifest({ version: 1, commit, tree, files });
const tmp = mkdtempSync(join(tmpdir(), 'pinler-source-context-'));
try {
  const name = join(tmp, manifestName);
  writeFileSync(name, JSON.stringify(manifest, null, 2) + '\n');
  const command = ['archive', '--format=tar', '--add-file=' + name];
  if (args.length) command.push('--output=' + args[1]);
  const archive = spawnSync('git', [...command, commit, '--', ...sourceRoots], { stdio: 'inherit' });
  if (archive.error) throw archive.error;
  if (archive.status !== 0) throw Error('Git could not write the distribution context.');
} finally {
  rmSync(tmp, { force: true, recursive: true });
}
