import type { LookupAddress } from 'node:dns';
import { lookup } from 'node:dns/promises';
import { isIP } from 'node:net';
import ipaddr from 'ipaddr.js';
import { Agent, fetch } from 'undici';

export const userAgent = 'EverPinler/0.1';

function publicAddress(value: string): boolean {
  const address = ipaddr.process(value);
  return (
    address.range() === 'unicast' &&
    (address.kind() === 'ipv4' || address.match(ipaddr.IPv6.parse('2000::'), 3))
  );
}

export interface PinnedAgentOptions {
  // Operators who deliver to their own private network opt in explicitly.
  allowPrivate?: boolean;
  lookup?: (host: string) => Promise<LookupAddress[]>;
}

function lookupAll(host: string): Promise<LookupAddress[]> {
  return lookup(host, { all: true });
}

// Resolves the host once, refuses private addresses, and pins the connection to the address it checked,
// so a host that changes its DNS answer between the check and the request cannot reach the internal network.
export async function pinnedAgent(url: URL, options: PinnedAgentOptions = {}) {
  const host = url.hostname.replace(/^\[|\]$/g, '');
  const records = isIP(host)
    ? [{ address: host, family: isIP(host) }]
    : await (options.lookup ?? lookupAll)(host);
  const reachesPrivate = records.some((record) => !publicAddress(record.address));
  const refused = reachesPrivate && !options.allowPrivate;
  if (!records.length || refused)
    throw new Error('The site must resolve exclusively to public internet addresses.');
  const selected = records.find((record) => record.family === 4) ?? records[0];
  return new Agent({
    connect: {
      lookup: (_hostname, lookupOptions, callback) => {
        if (typeof lookupOptions === 'object' && lookupOptions.all) callback(null, [selected]);
        else callback(null, selected.address, selected.family);
      },
    },
  });
}

export interface PostOptions extends PinnedAgentOptions {
  headers: Record<string, string>;
  timeoutMs?: number;
  signal?: AbortSignal;
}

// Sends a body to a site and reports only its status. Redirects are not followed, so a site cannot bounce
// the request toward an address that was never checked.
export async function postPublic(url: URL, body: string, options: PostOptions) {
  const dispatcher = await pinnedAgent(url, options);
  try {
    let signal = AbortSignal.timeout(options.timeoutMs ?? 10_000);
    if (options.signal) signal = AbortSignal.any([options.signal, signal]);
    const response = await fetch(url, {
      method: 'POST',
      dispatcher,
      redirect: 'manual',
      headers: { 'user-agent': userAgent, ...options.headers },
      body,
      signal,
    });
    await response.body?.cancel();
    return { status: response.status };
  } finally {
    await dispatcher.close();
  }
}

export interface RequestPublicOptions extends PinnedAgentOptions {
  method: string;
  headers: Record<string, string>;
  body?: string | Uint8Array;
  timeoutMs?: number;
  signal?: AbortSignal;
  maxBytes?: number;
}

// Sends a request to a site and reads its answer up to a size limit. Like postPublic, it never follows a redirect.
export async function requestPublic(url: URL, options: RequestPublicOptions) {
  const dispatcher = await pinnedAgent(url, options);
  const limit = options.maxBytes ?? 2_000_000;
  try {
    let signal = AbortSignal.timeout(options.timeoutMs ?? 20_000);
    if (options.signal) signal = AbortSignal.any([options.signal, signal]);
    const response = await fetch(url, {
      method: options.method,
      dispatcher,
      redirect: 'manual',
      headers: { 'user-agent': userAgent, ...options.headers },
      body: options.body,
      signal,
    });
    const chunks: Buffer[] = [];
    let bytes = 0;
    for await (const chunk of response.body ?? []) {
      bytes += chunk.length;
      if (bytes > limit) throw new Error('The site answered with more than ' + limit + ' bytes.');
      chunks.push(Buffer.from(chunk));
    }
    const answer = Buffer.concat(chunks);
    return { status: response.status, text: answer.toString('utf8'), bytes: answer,
      contentType: response.headers.get('content-type') };
  } finally {
    await dispatcher.close();
  }
}
