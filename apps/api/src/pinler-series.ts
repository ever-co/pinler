import { createHash } from 'node:crypto';

// Run history and baseline comparison accept a series only as a SHA-256 hex digest, the shape research runs carry.
export function pinlerSeries(key: string) {
  return createHash('sha256').update('pinler:' + key).digest('hex');
}
