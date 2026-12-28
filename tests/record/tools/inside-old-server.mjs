// SPDX-License-Identifier: Apache-2.0
// Loaded into the old tool server with --import. It tells the stand-in how long each request may take, and answers the
// address of the public keys, which must be https. The old code itself stays as it is.
const { PINLER_MCP_JWKS_URL: keysAddress, PINLER_RECORD_PUBLIC_KEYS: publicKeys } = process.env;
const waits = new WeakMap();
const realFetch = globalThis.fetch;
const realTimeout = AbortSignal.timeout;

AbortSignal.timeout = (milliseconds) => {
  const signal = realTimeout.call(AbortSignal, milliseconds);
  waits.set(signal, milliseconds);
  return signal;
};

globalThis.fetch = (address, options = {}) => {
  if (keysAddress && String(address) === keysAddress) {
    return Promise.resolve(new Response(publicKeys, { headers: { 'content-type': 'application/json' } }));
  }
  const wait = waits.get(options.signal);
  if (wait === undefined) return realFetch(address, options);
  const headers = new Headers(options.headers);
  headers.set('x-recorder-wait', String(wait));
  return realFetch(address, { ...options, headers });
};
