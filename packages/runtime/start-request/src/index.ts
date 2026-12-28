// SPDX-License-Identifier: Apache-2.0

/** What a person asked for on the start page, kept until a project can take it. */
export interface StartRequest {
  text: string;
  projectId?: string;
  /** The person sends it themselves: a link brought it into a workspace that was there before. */
  waits?: boolean;
}

const storageKey = 'pinler.start.request';
const longestRequest = 800;

/**
 * Takes the request out of the address, where the website puts it: in the part after `#`, which never reaches the log
 * of a server, or in the query when its form was sent without scripts.
 */
export function readRequestFromAddress(): string | null {
  const url = new URL(window.location.href);
  const fragment = new URLSearchParams(url.hash.slice(1));
  const written = fragment.get('prompt') ?? url.searchParams.get('prompt');
  const request = written?.trim();
  if (!request) return null;
  url.hash = '';
  url.searchParams.delete('prompt');
  window.history.replaceState(window.history.state, '', url.pathname + url.search);
  return request.slice(0, longestRequest);
}

export function keepRequest(request: StartRequest): void {
  try {
    sessionStorage.setItem(storageKey, JSON.stringify(request));
  } catch {
    // Private windows may refuse storage. The workspace still opens, only without the request in Ever SI.
  }
}

export function pendingRequest(): StartRequest | null {
  try {
    const value: unknown = JSON.parse(sessionStorage.getItem(storageKey) ?? 'null');
    if (!value || typeof value !== 'object') return null;
    const { text, projectId, waits } = value as Record<string, unknown>;
    if (typeof text !== 'string' || !text) return null;
    if (typeof projectId !== 'string') return { text };
    if (waits === true) return { text, projectId, waits };
    return { text, projectId };
  } catch {
    return null;
  }
}

/** Hands the request over once, to the project it was made for. */
export function takeRequestFor(projectId: string): StartRequest | null {
  const request = pendingRequest();
  if (!request || request.projectId !== projectId) return null;
  sessionStorage.removeItem(storageKey);
  return request;
}

const hostPattern = /\b(?:https?:\/\/)?((?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,24})(?=[/:\s,;)"'!?]|\.(?:\s|$)|$)/i;
const longestHost = 253;

// "node.js" or "robots.txt" in a request names a tool or a file, not the person's site.
const fileSuffixes = new Set(
  'js ts py md txt json html htm css php sh xml csv pdf png jpg svg yaml yml'.split(' '),
);

/** The first site named in the request, which becomes the project. */
export function siteInRequest(text: string): string | null {
  const named = hostPattern.exec(text)?.[1];
  if (!named) return null;
  const host = named.toLowerCase().replace(/^www\./, '');
  const suffix = host.split('.').pop() ?? '';
  const isTooLong = host.length > longestHost;
  const isFile = fileSuffixes.has(suffix);
  if (isTooLong || isFile) return null;
  return host;
}
