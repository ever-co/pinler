import { packageNotices, pinnedNoticeBytes, verifyInstalledCompiledArtifact, verifyInstalledGoRuntime, verifyNoticeBytes } from './pinned-notices.mjs';
import { readmeNotices } from './readme-notices.mjs';
import { createHash } from 'node:crypto';
import { mkdir, readdir, readFile, realpath, stat, writeFile } from 'node:fs/promises';
import { join, relative, resolve, sep } from 'node:path';

// Images that serve files and run none of the installed packages.
const sites = {
  documentation: { folder: 'apps/docs/build', built: 'the static documentation build' },
  web: { folder: 'apps/app/dist', built: 'the web app' }
};
const [role, destination] = process.argv.slice(2);
if (!['runtime', ...Object.keys(sites)].includes(role) || !destination) {
  throw new Error('Usage: node scripts/image-notices.mjs runtime|documentation|web <directory>');
}
const root = process.cwd();
const output = resolve(destination);
const texts = join(output, 'texts');
await mkdir(texts, { recursive: true });
const packages = [];
const bundledNotices = [];
const runtimeNotices = [];
const digests = new Set();
const noticeFile =
  /^(?:(?:licen[cs]es?|copying|copyright|notices?|third[-_. ]party[-_. ](?:licen[cs]es?|notices?))(?:$|[._ -])|.+\.licen[cs]e\.txt$)/i;
const codeFile = /\.(?:[cm]?js|jsx|tsx?|map|css|so|wasm|dll|exe|node|d\.ts)$/i;
const posix = (s) => s.split(sep).join('/');

async function entries(dir) {
  return (await readdir(dir, { withFileTypes: true })).sort((a, b) => a.name.localeCompare(b.name, 'en'));
}

async function storeNotice(bytes, source) {
  const digest = createHash('sha256').update(bytes).digest('hex');
  if (!digests.has(digest)) {
    digests.add(digest);
    await writeFile(join(texts, digest), bytes);
  }
  return { source, sha256: digest, file: 'texts/' + digest };
}

async function copyNotice(file, source) {
  return storeNotice(await readFile(file), source);
}

async function collectNotices(dir, sourceRoot, notices) {
  for (const entry of await entries(dir)) {
    const file = join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name !== 'node_modules' && entry.name !== '.git') await collectNotices(file, sourceRoot, notices);
    } else if (entry.isFile() && noticeFile.test(entry.name) && !codeFile.test(entry.name)) {
      notices.push(await copyNotice(file, posix(relative(sourceRoot, file))));
    }
  }
}

async function addPackage(dir, installedAt) {
  let manifestBytes;
  let manifest;
  try {
    manifestBytes = await readFile(join(dir, 'package.json'));
    manifest = JSON.parse(manifestBytes.toString('utf8'));
  } catch (error) {
    if (error.code === 'ENOENT') return;
    throw error;
  }
  if (!manifest.name || !manifest.version) throw new Error('Unidentified package at ' + installedAt);
  const notices = [];
  await collectNotices(dir, dir, notices);
  const license = manifest.license ?? manifest.licenses ?? null;
  const declaredFile = typeof license === 'string' && /^SEE LICEN[CS]E IN (.+)$/i.exec(license)?.[1];
  if (declaredFile) {
    const packageRoot = await realpath(dir);
    const referenced = await realpath(resolve(packageRoot, declaredFile)).catch((error) => {
      if (error.code !== 'ENOENT') throw error;
    });
    if (referenced && referenced.startsWith(packageRoot + sep) && (await stat(referenced)).isFile()) {
      const source = posix(relative(packageRoot, referenced));
      if (!notices.some((notice) => notice.source === source)) notices.push(await copyNotice(referenced, source));
    }
  }
  if (!notices.length) {
    for (const entry of await entries(dir)) {
      if (!entry.isFile() || !/^readme(?:\.md|\.markdown|\.txt)?$/i.test(entry.name)) continue;
      const original = await readFile(join(dir, entry.name));
      const text = original.toString('utf8');
      if (!Buffer.from(text).equals(original)) continue;
      for (const { contents, startLine, endLine } of readmeNotices(text)) {
        const notice = await storeNotice(Buffer.from(contents), entry.name);
        notices.push({ ...notice, startLine, endLine });
      }
    }
  }
  const pinned = packageNotices.get(manifest.name + '@' + manifest.version);
  let attributionReview;
  if (pinned) {
    verifyNoticeBytes(manifestBytes, pinned.manifestSha256);
    if (pinned.goRuntime) await verifyInstalledGoRuntime(dir, pinned.goRuntime);
    if (pinned.compiledArtifact) await verifyInstalledCompiledArtifact(dir, pinned.compiledArtifact);
    const { notices: sources, name, version, ...review } = pinned;
    attributionReview = review;
    for (const origin of sources) {
      const bytes = await pinnedNoticeBytes(dir, origin);
      const source = origin.publishedArchiveOnly ? pinned.tarball : origin.packagePath ?? origin.url;
      const notice = await storeNotice(bytes, source);
      notices.push({
        ...notice,
        origin: origin.kind,
        ...(origin.linkedBinary && { linkedBinary: origin.linkedBinary }),
        ...('packagePath' in origin && !origin.publishedArchiveOnly && { startLine: origin.startLine, endLine: origin.endLine }),
        ...(origin.publishedArchiveOnly && {
          archiveMember: 'package/' + origin.packagePath,
          archiveIntegrity: pinned.integrity,
          sourceStartLine: origin.startLine,
          sourceEndLine: origin.endLine,
        }),
        ...('component' in origin && { component: origin.component, componentVersion: origin.componentVersion }),
        ...('archiveMember' in origin && {
          archiveMember: origin.archiveMember,
          archiveSha256: origin.archiveSha256,
          ...('sourceStartLine' in origin && { sourceStartLine: origin.sourceStartLine, sourceEndLine: origin.sourceEndLine }),
          ...('sourceVersion' in origin && { sourceVersion: origin.sourceVersion, matchingFiles: origin.matchingFiles }),
        }),
      });
    }
  }
  packages.push({
    name: manifest.name,
    version: manifest.version,
    license,
    installedAt,
    ...(attributionReview && { attributionReview }),
    notices
  });
}

// pnpm stores real packages next to symlinks to their dependencies. Traverse only real directories.
async function packageDirectories(dir) {
  const result = [];
  for (const item of await entries(dir)) {
    if (!item.isDirectory() || item.name.startsWith('.')) continue;
    if (!item.name.startsWith('@')) {
      result.push(join(dir, item.name));
      continue;
    }
    for (const child of await entries(join(dir, item.name))) {
      if (child.isDirectory()) result.push(join(dir, item.name, child.name));
    }
  }
  return result;
}
const store = join(root, 'node_modules', '.pnpm');
for (const snapshot of await entries(store)) {
  if (!snapshot.isDirectory() || snapshot.name === 'node_modules') continue;
  const dir = join(store, snapshot.name, 'node_modules');
  for (const pkg of await packageDirectories(dir)) await addPackage(pkg, posix(relative(root, pkg)));
}
if (!packages.length) throw new Error('The Linux pnpm installation contains no package directories.');

if (role === 'runtime') {
  // The runtime base image also supplies npm and its bundled dependencies.
  async function globalPackages(dir) {
    for (const pkg of await packageDirectories(dir)) {
      await addPackage(pkg, pkg);
      const nested = join(pkg, 'node_modules');
      const installed = await stat(nested).catch((error) => {
        if (error.code !== 'ENOENT') throw error;
      });
      if (installed?.isDirectory()) await globalPackages(nested);
    }
  }
  await globalPackages('/usr/local/lib/node_modules');
  runtimeNotices.push(await copyNotice('/usr/local/LICENSE', '/usr/local/LICENSE'));
} else {
  const site = join(root, sites[role].folder);
  await collectNotices(site, site, bundledNotices);
}

packages.sort(
  (a, b) =>
    a.name.localeCompare(b.name, 'en') ||
    a.version.localeCompare(b.version, 'en') ||
    a.installedAt.localeCompare(b.installedAt, 'en')
);
const inventory = {
  format: 1,
  role,
  platform: process.platform,
  architecture: process.arch,
  node: process.version,
  scope:
    role === 'runtime'
      ? 'Installed pnpm packages in the runtime workspace and globally installed Node packages in the runtime base image.'
      : `Linux pnpm installation used for ${sites[role].built}, plus notices emitted in the served output.`,
  packages,
  bundledNotices,
  runtimeNotices
};
await writeFile(join(output, 'packages.json'), JSON.stringify(inventory, null, 2) + '\n');
console.log(
  'Recorded ' +
    packages.length +
    ' installed package directories and ' +
    digests.size +
    ' distinct notice files for ' +
    role +
    '.'
);
