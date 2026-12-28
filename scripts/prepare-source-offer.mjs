import { spawnSync } from 'node:child_process';
import { chmod, copyFile, lstat, mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { archivePath, gitBlob, manifestName, validateManifest } from './source-files.mjs';

// Run before installing dependencies. Only these verified bytes may enter the compiler and public archive.
const input = await realpath('.');
const selected = '/redistribution';
const manifestFile = join(input, manifestName);
if (await realpath(manifestFile).catch(() => '') !== manifestFile || !(await lstat(manifestFile)).isFile()) {
  throw Error('A redistribution build requires the committed context from scripts/redistribution-context.mjs or a downloaded source archive.');
}
const manifest = validateManifest(JSON.parse(await readFile(manifestFile, 'utf8')));
process.umask(0o022);
await mkdir(selected);
for (const { path, blob, mode } of manifest.files) {
  const source = resolve(input, path);
  if (await realpath(source) !== source || !(await lstat(source)).isFile()) throw Error('Expected a regular source file: ' + path);
  const bytes = await readFile(source);
  if (gitBlob(bytes) !== blob) throw Error('Source digest mismatch: ' + path);
  const destination = join(selected, path);
  await mkdir(dirname(destination), { recursive: true });
  await writeFile(destination, bytes, { mode: mode === '100755' ? 0o755 : 0o644, flag: 'wx' });
}
await writeFile(join(selected, manifestName), JSON.stringify(manifest, null, 2) + '\n', { flag: 'wx' });
const temp = await mkdtemp(join(tmpdir(), 'pinler-download-'));
try {
  const tarball = join(temp, 'source.tar.gz');
  const tar = spawnSync('tar', ['--sort=name', '--mtime=@0', '--owner=0', '--group=0', '--numeric-owner',
    '--format=gnu', '--use-compress-program=gzip -n', '-cf', tarball, '-C', selected, '.'], { stdio: 'inherit', env: { ...process.env, LC_ALL: 'C' } });
  if (tar.error) throw tar.error;
  if (tar.status !== 0) throw Error('Could not create the source download.');
  const asset = join(selected, archivePath);
  await mkdir(dirname(asset), { recursive: true });
  await copyFile(tarball, asset);
  await chmod(asset, 0o644);
} finally {
  await rm(temp, { recursive: true, force: true });
}
