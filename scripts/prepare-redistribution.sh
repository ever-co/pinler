#!/usr/bin/env bash
# Called in the build container after pnpm build. /redistribution becomes /srv in a fresh final stage.
set -euo pipefail

exclude_list=$(mktemp)
node --input-type=module >"$exclude_list" <<'JS'
import { lstat, readFile, readdir, realpath } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { dirname, relative, resolve } from 'node:path';
import { packageNotices, verifyInstalledCompiledArtifact, verifyNoticeBytes } from './scripts/pinned-notices.mjs';

const name = '@next/swc-linux-x64-gnu';
if (process.platform !== 'linux' || process.arch !== 'x64' || !process.report.getReport().header.glibcVersionRuntime) {
  throw new Error('The redistribution profile currently supports Linux amd64 with glibc.');
}
const web = createRequire(resolve('apps/web/package.json'));
const nextManifest = web.resolve('next/package.json');
const next = createRequire(nextManifest);
const manifest = await realpath(next.resolve(name + '/package.json'));
const bytes = await readFile(manifest);
const { name: installed, version } = JSON.parse(bytes);
const reviewed = packageNotices.get(name + '@' + version);
if (installed !== name || !reviewed?.compiledArtifact) throw new Error('Missing reviewed Next compiler identity.');

const store = 'node_modules/.pnpm';
const prefix = name.replace('/', '+') + '@';
const snapshots = (await readdir(store)).filter(entry => entry.startsWith(prefix));
const snapshot = store + '/' + prefix + version;
const pkg = resolve(snapshot, 'node_modules', name);
if (snapshots.length !== 1 || manifest !== resolve(pkg, 'package.json')) {
  throw new Error('Unexpected Next compiler package layout. Check the installed pnpm graph.');
}
verifyNoticeBytes(bytes, reviewed.manifestSha256);
await verifyInstalledCompiledArtifact(pkg, reviewed.compiledArtifact);
console.log('./' + snapshot);
for (const link of [resolve(dirname(nextManifest), '..', name), resolve(store, 'node_modules', name)]) {
  if (!(await lstat(link)).isSymbolicLink() || await realpath(link) !== pkg) {
    throw new Error('Unexpected pnpm optional dependency link for the Next compiler.');
  }
  console.log('./' + relative(process.cwd(), link));
}
JS

mkdir /redistribution
tar -cf - --no-wildcards --exclude-from="$exclude_list" . | tar -xf - -C /redistribution
if [[ -n "$(find /redistribution \( -name 'next-swc.linux-x64-gnu.node' -o -name 'swc-linux-x64-gnu' \) -print -quit)" ]]; then
  echo 'The selected runtime still contains the Linux compiler package or an importer link.' >&2
  exit 1
fi
