import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { execFile } from 'node:child_process';
import { mkdir, mkdtempDisposable, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import test from 'node:test';
import { packageNotices, pinnedNoticeBytes, sourceLines, verifyInstalledCompiledArtifact, verifyInstalledGoRuntime, verifyLinkedGoModule, verifyNoticeBytes } from './pinned-notices.mjs';
import { readmeNotices } from './readme-notices.mjs';

const grant = [
  'Copyright (c) original test author.',
  'Permission is hereby granted to inspect this fixture.',
  'The software is provided only for this test.',
  'Other dealings in the software.',
];
const section = ['License (MIT)', '-------------', ...grant, ''].join('\r\n');
const readme = '# Test package\r\n\r\n' + section + '## Usage\r\nUnrelated content.';

test('finds bounded original notice bytes under ATX and setext headings', () => {
  assert.deepEqual(readmeNotices(readme), [{ contents: section, startLine: 3, endLine: 8 }]);
  const markdown = [
    '## License ##',
    '',
    ...grant,
    '### Additional conditions',
    'Keep these terms.',
    '',
    '## Credits',
    'Other text.',
  ];
  assert.deepEqual(readmeNotices(markdown.join('\n')), [
    { contents: markdown.slice(0, 9).join('\n') + '\n', startLine: 1, endLine: 9 },
  ]);
});

test('a declaration, a code example or a partial grant does not become a README notice', () => {
  for (const text of [
    '## License\nMIT',
    '## License\n' + grant.slice(0, 2).join('\n'),
    ['~~~md', '## License', ...grant, '~~~'].join('\n'),
    ['## License', '~~~md', ...grant, '~~~'].join('\n'),
    ['## Tutorial', ...grant].join('\n'),
  ]) {
    assert.deepEqual(readmeNotices(text), []);
  }
});

test('the image generator indexes excerpt bytes and honors existing dedicated notices', async () => {
  await using directory = await mkdtempDisposable(join(tmpdir(), 'pinler-packaged-notice-'));
  const root = directory.path;
  for (const name of ['readme-only', 'dedicated']) {
    const dir = join(root, 'node_modules', '.pnpm', name + '@1.0.0', 'node_modules', name);
    await mkdir(dir, { recursive: true });
    await writeFile(join(dir, 'package.json'), JSON.stringify({ name, version: '1.0.0', license: 'MIT' }));
    await writeFile(join(dir, 'README.md'), readme);
    if (name === 'dedicated') await writeFile(join(dir, 'LICENSE'), 'Existing packaged notice.\n');
  }
  await mkdir(join(root, 'apps', 'docs', 'build'), { recursive: true });
  const output = join(root, 'notices');
  await promisify(execFile)(
    process.execPath,
    [fileURLToPath(new URL('./image-notices.mjs', import.meta.url)), 'documentation', output],
    { cwd: root },
  );
  const inventory = JSON.parse(await readFile(join(output, 'packages.json'), 'utf8'));
  const records = Object.fromEntries(inventory.packages.map((p) => [p.name, p]));
  assert.deepEqual(
    records.dedicated.notices.map((n) => n.source),
    ['LICENSE'],
  );
  const notices = records['readme-only'].notices;
  assert.equal(notices.length, 1);
  const [excerpt] = notices;
  assert.deepEqual([excerpt.source, excerpt.startLine, excerpt.endLine], ['README.md', 3, 8]);
  assert.equal(excerpt.sha256, createHash('sha256').update(section).digest('hex'));
  assert.deepEqual(await readFile(join(output, excerpt.file)), Buffer.from(section));
});

test('reviewed upstream notice bytes match their pinned hashes and retain distinct evidence statuses', async () => {
  const checked = new Set();
  for (const row of packageNotices.values()) {
    assert.match(row.manifestSha256, /^[a-f0-9]{64}$/);
    assert.match(row.integrity, /^(sha512|sha1)-/);
    for (const notice of row.notices.filter(n => n.url || n.publishedArchiveOnly)) {
      if (checked.has(notice.sha256)) continue;
      verifyNoticeBytes(await pinnedNoticeBytes('.', { sha256: notice.sha256 }), notice.sha256);
      checked.add(notice.sha256);
    }
    if (['partial', 'no-publisher-notice'].includes(row.evidenceStatus)) assert.ok(row.remainingReview);
  }
  assert.ok(checked.size);
  assert.deepEqual(packageNotices.get('@npmcli/agent@4.0.2').notices, []);
  const bundled = packageNotices.get('drizzle-kit@0.31.11');
  assert.equal(bundled.evidenceStatus, 'partial');
  assert.equal(bundled.notices[0].kind, 'bundled-component-attribution');
  const native = packageNotices.get('@img/sharp-libvips-linux-x64@1.3.4');
  const components = native.notices.filter(n => n.archiveMember);
  assert.equal(new Set(components.map(n => n.component)).size, 28);
  assert.ok(components.every(n => n.componentVersion && /^[a-f0-9]{64}$/.test(n.archiveSha256)));

  const compiler = packageNotices.get('@next/swc-linux-x64-gnu@16.4.6');
  const qstring = compiler.notices.find(n => n.component === 'qstring');
  assert.deepEqual([qstring.archiveMember, qstring.sourceStartLine, qstring.sourceEndLine], ['qstring-0.7.2/README.md', 17, 25]);
  const contents = await pinnedNoticeBytes('.', qstring);
  assert.match(contents.toString(), /^### MIT License\r?\n/);
  assert.match(contents.toString(), /Copyright 2017 Martin Algesten/);
  assert.equal(compiler.evidenceStatus, 'partial');
  assert.match(compiler.remainingReview, /parcel_sourcemap 2\.1\.1/);
  assert.ok(!compiler.notices.some(n => n.component === 'parcel_sourcemap'));
});

test('the build rejects a changed manifest that reuses a reviewed package name and version', async () => {
  await using directory = await mkdtempDisposable(join(tmpdir(), 'pinler-reviewed-manifest-'));
  const root = directory.path;
  const dir = join(root, 'node_modules', '.pnpm', 'client-only@0.0.1', 'node_modules', 'client-only');
  await mkdir(dir, { recursive: true });
  await writeFile(join(dir, 'package.json'), JSON.stringify({ name: 'client-only', version: '0.0.1' }));
  await mkdir(join(root, 'apps', 'docs', 'build'), { recursive: true });
  const script = fileURLToPath(new URL('./image-notices.mjs', import.meta.url));
  await assert.rejects(promisify(execFile)(process.execPath, [script, 'documentation', join(root, 'out')], { cwd: root }),
    /reviewed original and the installed notice bytes differ/);
});

test('pinned file ranges preserve arbitrary original bytes and reject missing lines or checksum drift', () => {
  const bytes = Buffer.from([255, 13, 10, 97, 10, 0]);
  assert.deepEqual(sourceLines(bytes, 2, 3), bytes.subarray(3));
  assert.throws(() => sourceLines(bytes, 3, 2), /range/);
  assert.throws(() => sourceLines(bytes, 2, 4), /range/);
  assert.throws(() => verifyNoticeBytes(bytes, '0'.repeat(64)), /differ/);
});

test('a linked Go notice requires the exact binary, ELF signature and complete dependency record', () => {
  const binary = Buffer.from('\x7fELF\x00\nmod\texample.org/tool\t(devel)\t\ndep\texample.org/lib\tv1.2.0\th1:example=\n\0example.org/lib.Fn\0');
  const linked = { module: 'example.org/lib', version: 'v1.2.0', sum: 'h1:example=', symbol: 'example.org/lib.Fn', sha256: hash(binary) };
  function hash(bytes) {
    return createHash('sha256').update(bytes).digest('hex');
  }
  verifyLinkedGoModule(binary, linked);
  assert.throws(() => verifyLinkedGoModule(Buffer.concat([binary, Buffer.from('x')]), linked), /differ/);
  for (const changed of [{ module: 'example.org/li' }, { version: 'v1.2' }, { sum: 'h1:example' }, { symbol: 'example.org/lib.F' }]) {
    assert.throws(() => verifyLinkedGoModule(binary, { ...linked, ...changed }), /absent/);
  }
  const nonElf = binary.subarray(4);
  assert.throws(() => verifyLinkedGoModule(nonElf, { ...linked, sha256: hash(nonElf) }), /absent/);
});

test('runtime release verification checks the inline build info or the recorded runtime string header', async () => {
  await using dir = await mkdtempDisposable(join(tmpdir(), 'pinler-compiler-version-'));
  const bytes = Buffer.alloc(192);
  bytes.write('\x7fELF', 0, 'latin1');
  bytes.write('\0runtime.main\0', 8);
  bytes.write('\xff Go buildinf:', 32, 'latin1');
  bytes[47] = 2;
  const version = 'go1.20.7';
  bytes[64] = version.length;
  bytes.write(version, 65);
  bytes.writeBigUInt64LE(1234n, 112);
  bytes.writeBigUInt64LE(BigInt(version.length), 120);
  await writeFile(join(dir.path, 'binary'), bytes);
  const runtime = { version, runtimeSymbol: 'runtime.main', packagePath: 'binary', binarySha256: createHash('sha256').update(bytes).digest('hex') };
  const standard = { ...runtime, buildInfoOffset: 32 };
  const retained = { ...runtime, runtimeVersionString: { fileOffset: 65, headerOffset: 112, virtualAddress: 1234 } };
  await verifyInstalledGoRuntime(dir.path, standard);
  await verifyInstalledGoRuntime(dir.path, retained);
  for (const r of [standard, retained]) {
    await assert.rejects(verifyInstalledGoRuntime(dir.path, { ...r, version: 'go1.20.8' }), /identity/);
    await assert.rejects(verifyInstalledGoRuntime(dir.path, { ...r, runtimeSymbol: 'runtime.mai' }), /identity/);
  }
  await assert.rejects(verifyInstalledGoRuntime(dir.path, { ...retained, runtimeVersionString: {
    ...retained.runtimeVersionString, virtualAddress: 1235,
  } }), /identity/);
});
test('compiled notices require the frozen binary, format, exact source markers and complete embedded files', async () => {
  await using dir = await mkdtempDisposable(join(tmpdir(), 'pinler-compiled-'));
  const marker = { component: 'fixture', version: '1.0.0', text: 'fixture-1.0.0/src/lib.rs', offset: 8 };
  const content = Buffer.from('fixture data');
  const hash = bytes => createHash('sha256').update(bytes).digest('hex');
  for (const [format, signature] of [['elf64le', '7f454c4602010100'], ['wasm', '0061736d01000000']]) {
    const bytes = Buffer.concat([Buffer.from(signature, 'hex'), Buffer.from(marker.text), content]);
    const file = { component: 'fixture data', version: '1.0.0', offset: bytes.length - content.length,
      length: content.length, sha256: hash(content) };
    const artifact = { format, packagePath: 'binding', sha256: hash(bytes), sourceMarkers: [marker], embeddedFiles: [file] };
    await writeFile(join(dir.path, 'binding'), bytes);
    await verifyInstalledCompiledArtifact(dir.path, artifact);
    for (const difference of [
      { format: format === 'wasm' ? 'elf64le' : 'wasm' }, { sha256: hash(content) }, { sourceMarkers: [] },
      { sourceMarkers: [{ ...marker, offset: 0 }] }, { embeddedFiles: [{ ...file, length: content.length + 1 }] },
      { embeddedFiles: [{ ...file, offset: -1 }] }, { embeddedFiles: [{ ...file, sha256: hash(bytes) }] },
    ]) await assert.rejects(verifyInstalledCompiledArtifact(dir.path, { ...artifact, ...difference }));
  }
});
