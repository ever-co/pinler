import { createHash } from 'node:crypto';
import { readFile, realpath } from 'node:fs/promises';
import { join, sep } from 'node:path';

const catalog = new URL('../third-party/package-notices/', import.meta.url);
const records = JSON.parse(await readFile(new URL('packages.json', catalog), 'utf8'));
export const packageNotices = new Map(records.map(row => [row.name + '@' + row.version, row]));
if (packageNotices.size !== records.length) throw new Error('Duplicate reviewed notice package.');

export function verifyNoticeBytes(bytes, expected) {
  if (!/^[a-f0-9]{64}$/.test(expected) || createHash('sha256').update(bytes).digest('hex') !== expected) {
    throw new Error('The reviewed original and the installed notice bytes differ.');
  }
}

// Include complete source lines, preserving their bytes and original line terminators.
export function sourceLines(bytes, first, last) {
  if (!Number.isSafeInteger(first) || !Number.isSafeInteger(last) || first < 1 || last < first) {
    throw new Error('Invalid reviewed notice range.');
  }
  let offset = 0;
  let start;
  for (let line = 1; offset < bytes.length; line++) {
    if (line === first) start = offset;
    const next = bytes.indexOf(10, offset);
    offset = next < 0 ? bytes.length : next + 1;
    if (line === last) return bytes.subarray(start, offset);
  }
  throw new Error('Reviewed notice range exceeds the published file.');
}

async function packageBytes(dir, path) {
  const folder = await realpath(dir);
  const file = await realpath(join(folder, path));
  if (!file.startsWith(folder + sep)) throw new Error('Reviewed file is outside the package.');
  return readFile(file);
}

export async function verifyInstalledCompiledArtifact(dir, artifact) {
  const bytes = await packageBytes(dir, artifact.packagePath);
  verifyNoticeBytes(bytes, artifact.sha256);
  const headers = { elf64le: '7f454c46020101', wasm: '0061736d01000000' };
  const header = headers[artifact.format];
  if (typeof header !== 'string' || !bytes.subarray(0, header.length / 2).equals(Buffer.from(header, 'hex'))) {
    throw new Error('Unexpected reviewed artifact format.');
  }
  function span(record, length) {
    const { component, version, offset } = record;
    if (!component || !version || !Number.isSafeInteger(offset) || offset < 0 ||
        !Number.isSafeInteger(length) || length < 1 || offset > bytes.length - length) {
      throw new Error('Invalid compiled component identity or byte range.');
    }
    return bytes.subarray(offset, offset + length);
  }
  if (!artifact.sourceMarkers?.length) throw new Error('A compiled source marker is required.');
  for (const marker of artifact.sourceMarkers) {
    const expected = Buffer.from(marker.text, 'utf8');
    if (!span(marker, expected.length).equals(expected)) throw new Error('Compiled source marker differs.');
  }
  for (const file of artifact.embeddedFiles ?? []) verifyNoticeBytes(span(file, file.length), file.sha256);
}

export function verifyLinkedGoModule(bytes, linked) {
  verifyNoticeBytes(bytes, linked.sha256);
  const record = Buffer.from('\ndep\t' + linked.module + '\t' + linked.version + '\t' + linked.sum + '\n');
  const symbol = Buffer.from('\0' + linked.symbol + '\0');
  if (!bytes.subarray(0, 4).equals(Buffer.from([0x7f, 0x45, 0x4c, 0x46]))
      || !bytes.includes(record) || !bytes.includes(symbol)) {
    throw new Error('Expected Go module identity is absent from the reviewed ELF.');
  }
}

export async function verifyInstalledGoRuntime(dir, runtime) {
  const bytes = await packageBytes(dir, runtime.packagePath);
  verifyNoticeBytes(bytes, runtime.binarySha256);
  const version = Buffer.from(runtime.version);
  const symbol = Buffer.from('\0' + runtime.runtimeSymbol + '\0');
  const fail = () => { throw new Error('Go runtime identity differs from the reviewed ELF.'); };
  if (bytes.subarray(0, 4).toString('hex') !== '7f454c46' || !bytes.includes(symbol)) fail();
  if ('buildInfoOffset' in runtime) {
    const at = runtime.buildInfoOffset;
    const magic = Buffer.from('\xff Go buildinf:', 'latin1');
    if (!bytes.subarray(at, at + magic.length).equals(magic) || !(bytes[at + 15] & 2)
        || bytes[at + 32] !== version.length || !bytes.subarray(at + 33, at + 33 + version.length).equals(version)) fail();
    return;
  }
  // This publisher build retains runtime.buildVersion as an amd64 Go string.
  const { fileOffset, headerOffset, virtualAddress } = runtime.runtimeVersionString;
  if (!bytes.subarray(fileOffset, fileOffset + version.length).equals(version)
      || bytes.readBigUInt64LE(headerOffset) !== BigInt(virtualAddress)
      || bytes.readBigUInt64LE(headerOffset + 8) !== BigInt(version.length)) fail();
}

export async function pinnedNoticeBytes(dir, notice) {
  if (notice.linkedBinary) {
    verifyLinkedGoModule(await packageBytes(dir, notice.linkedBinary.packagePath), notice.linkedBinary);
  }
  let bytes;
  if ('packagePath' in notice && !notice.publishedArchiveOnly) {
    bytes = sourceLines(await packageBytes(dir, notice.packagePath), notice.startLine, notice.endLine);
  } else {
    if (!/^[a-f0-9]{64}$/.test(notice.sha256)) throw new Error('Invalid reviewed notice digest.');
    bytes = await readFile(new URL('texts/' + notice.sha256 + '.txt', catalog));
  }
  verifyNoticeBytes(bytes, notice.sha256);
  return bytes;
}
