// SPDX-License-Identifier: Apache-2.0
// Writes the archives of the program `pinler`: a gzip tar for Linux and macOS, a zip for Windows. No library is needed,
// and the same files give the same bytes on every computer.
import { crc32, deflateRawSync, gzipSync } from 'node:zlib';

const BLOCK = 512;
/** The time written into every entry: 1 January 2026, so an archive depends on its files only. */
const STAMP = Date.UTC(2026, 0, 1) / 1000;

/** A gzip tar of `files`: `[{ name, bytes, mode }]`. */
export function tarGz(files) {
  const parts = files.flatMap((file) => [tarHeader(file), padded(file.bytes)]);
  parts.push(Buffer.alloc(BLOCK * 2));
  return gzipSync(Buffer.concat(parts), { level: 9, mtime: 0 });
}

function tarHeader({ name, bytes, mode }) {
  if (Buffer.byteLength(name) > 100) throw Error(`The name ${name} is too long for a tar entry.`);
  const header = Buffer.alloc(BLOCK);
  header.write(name, 0, 100, 'utf8');
  header.write(octal(mode, 8), 100);
  header.write(octal(0, 8), 108);
  header.write(octal(0, 8), 116);
  header.write(octal(bytes.length, 12), 124);
  header.write(octal(STAMP, 12), 136);
  header.fill(' ', 148, 156);
  header.write('0', 156);
  header.write('ustar\u000000', 257, 'latin1');
  header.write('root', 265);
  header.write('root', 297);
  const sum = header.reduce((total, byte) => total + byte, 0);
  header.write(`${sum.toString(8).padStart(6, '0')}\u0000 `, 148, 'latin1');
  return header;
}

function octal(value, width) {
  return `${value.toString(8).padStart(width - 1, '0')}\u0000`;
}

function padded(bytes) {
  const rest = bytes.length % BLOCK;
  if (rest === 0) return bytes;
  return Buffer.concat([bytes, Buffer.alloc(BLOCK - rest)]);
}

/** A zip of `files`: `[{ name, bytes, mode }]`, each compressed. */
export function zip(files) {
  const locals = [];
  const central = [];
  let offset = 0;
  for (const file of files) {
    const name = Buffer.from(file.name, 'utf8');
    const packed = deflateRawSync(file.bytes, { level: 9 });
    const sum = crc32(file.bytes);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0x0800, 6);
    local.writeUInt16LE(8, 8);
    writeTime(local, 10);
    local.writeUInt32LE(sum, 14);
    local.writeUInt32LE(packed.length, 18);
    local.writeUInt32LE(file.bytes.length, 22);
    local.writeUInt16LE(name.length, 26);
    locals.push(local, name, packed);
    central.push(centralEntry(file, name, packed, sum, offset));
    offset += local.length + name.length + packed.length;
  }
  const directory = Buffer.concat(central);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, directory, end]);
}

function centralEntry(file, name, packed, sum, offset) {
  const entry = Buffer.alloc(46);
  entry.writeUInt32LE(0x02014b50, 0);
  entry.writeUInt16LE((3 << 8) | 20, 4);
  entry.writeUInt16LE(20, 6);
  entry.writeUInt16LE(0x0800, 8);
  entry.writeUInt16LE(8, 10);
  writeTime(entry, 12);
  entry.writeUInt32LE(sum, 16);
  entry.writeUInt32LE(packed.length, 20);
  entry.writeUInt32LE(file.bytes.length, 24);
  entry.writeUInt16LE(name.length, 28);
  entry.writeUInt32LE(((0o100000 | file.mode) << 16) >>> 0, 38);
  entry.writeUInt32LE(offset, 42);
  return Buffer.concat([entry, name]);
}

/** 1 January 2026 at midnight, as a zip writes a time. */
function writeTime(buffer, at) {
  buffer.writeUInt16LE(0, at);
  buffer.writeUInt16LE(((2026 - 1980) << 9) | (1 << 5) | 1, at + 2);
}
