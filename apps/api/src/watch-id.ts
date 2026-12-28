import { createHash } from 'node:crypto';

// UUID v5 under the project namespace keeps concurrent and retried saves on the same row.
export function watchId(projectId: string, name: string) {
  const bytes = createHash('sha1').update(Buffer.from(projectId.replaceAll('-', ''), 'hex'))
    .update(name).digest().subarray(0, 16);
  bytes[6] = (bytes[6]! & 15) | 0x50;
  bytes[8] = (bytes[8]! & 63) | 0x80;
  const hex = bytes.toString('hex');
  return [hex.slice(0, 8), hex.slice(8, 12), hex.slice(12, 16), hex.slice(16, 20), hex.slice(20)].join('-');
}
