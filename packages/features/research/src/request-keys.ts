// SPDX-License-Identifier: Apache-2.0

/**
 * The keys of requests that cost money. A request keeps its key until the server confirms it, so a second click after a
 * lost answer finds the run or the schedule of the first one and does not pay for another.
 */
export function requestKeys() {
  const waiting = new Map<string, string>();
  return {
    of(request: unknown): string {
      const name = JSON.stringify(request);
      const key = waiting.get(name) ?? crypto.randomUUID();
      waiting.set(name, key);
      return key;
    },
    /** The server took the request. The same one made again is a new run or schedule. */
    confirm(request: unknown): void {
      waiting.delete(JSON.stringify(request));
    },
  };
}
