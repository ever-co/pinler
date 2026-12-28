// SPDX-License-Identifier: Apache-2.0

/**
 * The keys of requests a model is paid for. A request keeps its key until the server took it, so a second click after a
 * lost answer finds the attempt of the first one and pays for no other.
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
    /** The server took the request. The same one made again is a new attempt. */
    confirm(request: unknown): void {
      waiting.delete(JSON.stringify(request));
    },
  };
}
