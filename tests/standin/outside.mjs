// SPDX-License-Identifier: Apache-2.0
// Loaded with `node --import` into a Node server of the old app: whatever it sends to the web goes to the stand-in
// named by PINLER_STANDIN_URL, with the address it meant. Calls to this computer stay as they are.
import dns from 'node:dns';
import { registerHooks, syncBuiltinESMExports } from 'node:module';
import { isIP } from 'node:net';
import { addressHeader } from './src/server.mjs';

const standIn = process.env.PINLER_STANDIN_URL;
if (!standIn) throw new Error('PINLER_STANDIN_URL names the stand-in and must be set.');
const nativeFetch = globalThis.fetch;
const nativeLookup = dns.promises.lookup;
const localHosts = new Set(['127.0.0.1', 'localhost', '[::1]', '::1']);
const redirects = new Set([301, 302, 303, 307, 308]);
const redirectLimit = 20;
// Any public address passes the check of the old code. Nothing ever connects to it.
const publicAddress = { address: '93.184.215.14', family: 4 };

async function ask(url, request, body) {
  const headers = new Headers(request.headers);
  headers.set(addressHeader, url.href);
  return nativeFetch(standIn, { method: request.method, headers, body, redirect: 'manual', signal: request.signal });
}

async function standInFetch(input, init = {}) {
  const { dispatcher: _, ...options } = init;
  const address = input instanceof Request ? input.url : String(input);
  if (localHosts.has(new URL(address).hostname)) return nativeFetch(input, options);
  const request = new Request(input, options);
  const body = request.body ? await request.arrayBuffer() : undefined;
  let url = new URL(address);
  for (let step = 0; step <= redirectLimit; step += 1) {
    const response = await ask(url, request, body);
    const target = response.headers.get('location');
    const moved = redirects.has(response.status) && target !== null;
    if (!moved || request.redirect === 'manual') return response;
    if (request.redirect === 'error') throw new TypeError('fetch failed');
    url = new URL(target, url);
  }
  throw new TypeError('fetch failed');
}

globalThis.fetch = standInFetch;
globalThis[Symbol.for('ever-pinler.standin.fetch')] = standInFetch;

dns.promises.lookup = async (host, options) => {
  if (isIP(host) || localHosts.has(host)) return nativeLookup(host, options);
  return options?.all ? [publicAddress] : publicAddress;
};
dns.promises.resolveTxt = async (host) => {
  const response = await nativeFetch(standIn + '/_standin/txt/' + encodeURIComponent(host));
  const records = await response.json();
  if (!records) throw Object.assign(new Error('queryTxt ENOTFOUND ' + host), { code: 'ENOTFOUND' });
  return records.map((record) => [record]);
};
syncBuiltinESMExports();

// The crawler imports `fetch` from undici by name, so that module is replaced for it.
registerHooks({
  resolve(specifier, context, nextResolve) {
    const found = nextResolve(specifier, context);
    if (specifier !== 'undici') return found;
    const replacement = new URL('./src/undici.mjs', import.meta.url);
    if (context.parentURL === replacement.href) return found;
    replacement.searchParams.set('real', found.url);
    return { url: replacement.href, format: 'module', shortCircuit: true };
  },
});
