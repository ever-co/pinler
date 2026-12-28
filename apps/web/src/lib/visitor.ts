'use client';

// The website hands the visitor's request over in the address fragment, which never reaches a server log.
// Its form sent without scripts puts the request in the query instead.
const storageKey = 'pinler.start.request';
const maxRequestLength = 800;

export type PendingRequest = { text: string; projectId?: string };

export function readRequestFromAddress(): string | null {
  const url = new URL(window.location.href);
  const fragment = new URLSearchParams(url.hash.slice(1));
  const text = fragment.get('prompt') ?? url.searchParams.get('prompt');
  const request = text?.trim();
  if (!request) return null;
  url.hash = '';
  url.searchParams.delete('prompt');
  window.history.replaceState(null, '', url.pathname + url.search);
  return request.slice(0, maxRequestLength);
}

export function keepRequest(request: PendingRequest) {
  try {
    sessionStorage.setItem(storageKey, JSON.stringify(request));
  } catch {
    // Private windows may refuse storage. The workspace still opens, only without the request in Ever SI.
  }
}

export function pendingRequest(): PendingRequest | null {
  try {
    const value: unknown = JSON.parse(sessionStorage.getItem(storageKey) ?? 'null');
    if (!value || typeof value !== 'object') return null;
    const { text, projectId } = value as Record<string, unknown>;
    if (typeof text !== 'string' || !text) return null;
    if (typeof projectId !== 'string') return { text };
    return { text, projectId };
  } catch {
    return null;
  }
}

export function takeRequestFor(projectId: string): string | null {
  const request = pendingRequest();
  if (!request || request.projectId !== projectId) return null;
  sessionStorage.removeItem(storageKey);
  return request.text;
}

const hostPattern = /\b(?:https?:\/\/)?((?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,24})(?=[\/:\s,;)"'!?]|\.(?:\s|$)|$)/i;

// "node.js" or "robots.txt" in a request names a tool or a file, not the visitor's site.
const fileSuffixes = new Set(['js', 'ts', 'py', 'md', 'txt', 'json', 'html', 'htm', 'css', 'php', 'sh', 'xml',
  'csv', 'pdf', 'png', 'jpg', 'svg', 'yaml', 'yml']);

// The first site named in the request becomes the project, so the visitor does not fill a form first.
export function siteInRequest(text: string): string | null {
  const match = hostPattern.exec(text);
  if (!match) return null;
  const host = match[1]!.toLowerCase().replace(/^www\./, '');
  const suffix = host.split('.').pop() ?? '';
  const tooLong = host.length > 253;
  const namesAFile = fileSuffixes.has(suffix);
  if (tooLong || namesAFile) return null;
  return host;
}

function leadingZeroBits(bytes: Uint8Array) {
  let bits = 0;
  for (const byte of bytes) {
    if (byte === 0) {
      bits += 8;
      continue;
    }
    return bits + Math.clz32(byte) - 24;
  }
  return bits;
}

// A short computation before a workspace is made, so that opening many of them costs a script real time.
export async function solveChallenge(challenge: string, bits: number, signal?: AbortSignal): Promise<string> {
  const encoder = new TextEncoder();
  const batch = 512;
  for (let start = 0; ; start += batch) {
    if (signal?.aborted) throw new DOMException('Stopped', 'AbortError');
    const candidates = Array.from({ length: batch }, (_, offset) => (start + offset).toString(36));
    const digests = await Promise.all(
      candidates.map((proof) => crypto.subtle.digest('SHA-256', encoder.encode(challenge + ':' + proof)))
    );
    const found = digests.findIndex((digest) => leadingZeroBits(new Uint8Array(digest)) >= bits);
    if (found >= 0) return candidates[found]!;
  }
}
