import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import assert from 'node:assert/strict';
import { packageNotices } from './pinned-notices.mjs';

const [directory, role] = process.argv.slice(2);
if (!directory || !['runtime', 'documentation', 'web'].includes(role)) {
  throw new Error('Usage: node scripts/verify-image-notices.mjs <exported-directory> runtime|documentation|web');
}
const inventory = JSON.parse(await readFile(join(directory, 'packages.json'), 'utf8'));
assert.equal(inventory.format, 1);
assert.equal(inventory.role, role);
assert.equal(inventory.platform, 'linux');
assert.ok(inventory.architecture && inventory.packages.length);
const referenced = new Set();
for (const record of inventory.packages) {
  assert.ok(record.name && record.version && record.installedAt);
  assert.ok(Object.hasOwn(record, 'license') && Array.isArray(record.notices));
  const reviewed = packageNotices.get(record.name + '@' + record.version);
  if (reviewed?.compiledArtifact) {
    assert.deepEqual(record.attributionReview?.compiledArtifact, reviewed.compiledArtifact);
    for (const source of reviewed.notices.filter(n => n.kind === 'compiled-component-notice')) {
      const actual = record.notices.find(n => n.origin === source.kind && n.component === source.component &&
        n.componentVersion === source.componentVersion && n.source === source.url && n.archiveMember === source.archiveMember);
      assert.ok(actual && actual.sha256 === source.sha256 && actual.archiveSha256 === source.archiveSha256 &&
        actual.sourceStartLine === source.sourceStartLine && actual.sourceEndLine === source.sourceEndLine,
        record.name + ' compiled component notice for ' + source.component);
    }
  }
  if (reviewed?.goRuntime) {
    assert.deepEqual(record.attributionReview?.goRuntime, reviewed.goRuntime);
    for (const pinned of reviewed.notices.filter(n => n.kind === 'go-runtime-release-notice')) {
      const actual = record.notices.find(n => n.origin === pinned.kind && n.archiveMember === pinned.archiveMember);
      assert.ok(actual && actual.sha256 === pinned.sha256 && actual.archiveSha256 === pinned.archiveSha256
        && actual.source === pinned.url && actual.sourceVersion === reviewed.goRuntime.version);
    }
  }
  for (const pinned of reviewed?.notices.filter(n => n.linkedBinary) ?? []) {
    const actual = record.notices.find(n => n.origin === pinned.kind && n.sha256 === pinned.sha256 && n.source === pinned.url);
    assert.deepEqual(actual?.linkedBinary, pinned.linkedBinary, record.name + ' linked module attribution');
  }
}
if (role === 'runtime') assert.ok(inventory.runtimeNotices.some((n) => n.source === '/usr/local/LICENSE'));
for (const notice of [
  ...inventory.runtimeNotices,
  ...inventory.bundledNotices,
  ...inventory.packages.flatMap((p) => p.notices)
]) {
  if ('startLine' in notice || 'endLine' in notice) {
    assert.ok(Number.isSafeInteger(notice.startLine) && notice.startLine > 0);
    assert.ok(Number.isSafeInteger(notice.endLine) && notice.endLine >= notice.startLine);
  }
  assert.match(notice.sha256, /^[a-f0-9]{64}$/);
  assert.equal(notice.file, 'texts/' + notice.sha256);
  if (referenced.has(notice.sha256)) continue;
  const content = await readFile(join(directory, notice.file));
  assert.equal(createHash('sha256').update(content).digest('hex'), notice.sha256, notice.source);
  referenced.add(notice.sha256);
}
assert.ok(referenced.size);
const os = (await readFile(join(directory, 'os-packages.tsv'), 'utf8')).replace(/\n$/, '').split('\n');
assert.match(os[0], /^package\tversion\t(?:declared_license|copyright_file)$/);
assert.ok(os.length > 1 && os.slice(1).every((row) => row.split('\t').length === 3));
assert.deepEqual(await readFile(join(directory, 'LICENSE')), await readFile(new URL('../LICENSE', import.meta.url)));
console.log(
  role +
    ': verified ' +
    inventory.packages.length +
    ' package records, ' +
    referenced.size +
    ' notice file hashes and ' +
    (os.length - 1) +
    ' operating-system packages.'
);
