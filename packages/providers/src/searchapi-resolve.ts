import { setTimeout as delay } from 'node:timers/promises';
import { citationUrl } from './citations.js';
import { isGoogleRedirect, obj, rows, str, type Row } from './vendor-utils.js';

const endpoint = 'https://www.searchapi.io/api/v1/search?engine=google_resolve';
const batchLimit = 25;

export async function resolveGoogleResults(input: unknown, authorization: string) {
  const tokens = new Map<string, string>();
  const rowTokens = new Map<number, string>();
  let wrappedRows = 0;
  if (Array.isArray(input)) {
    for (const [i, raw] of input.entries()) {
      const row = obj(raw);
      const link = citationUrl(row.link);
      if (!link || !isGoogleRedirect(link)) continue;
      wrappedRows++;
      const token = str(row.link_token);
      if (!token.trim() || token.length > 5000) continue;
      if (!tokens.has(token) && tokens.size < batchLimit) tokens.set(token, 'row-' + i);
      if (tokens.has(token)) rowTokens.set(i, token);
    }
  }
  if (!Array.isArray(input) || !wrappedRows) return { items: input };

  const resolved = new Map<string, string>();
  let batch = [...tokens].map(([link_token, id]) => ({ id, link_token }));
  let requests = 0;
  while (batch.length && requests < 2) {
    requests++;
    let data: Row;
    try {
      const response = await fetch(endpoint, {
        method: 'POST', redirect: 'error', signal: AbortSignal.timeout(15000),
        headers: { Authorization: authorization, 'Content-Type': 'application/json' },
        body: JSON.stringify({ engine: 'google_resolve', results: batch }),
      });
      if (!response.ok) break;
      data = obj(await response.json());
    } catch {
      // The original search remains usable when its optional lookup is unavailable.
      break;
    }
    const byId = new Map<string, Row | null>();
    for (const row of rows(data.results)) {
      const id = str(row.id);
      byId.set(id, byId.has(id) ? null : row);
    }
    batch = batch.filter(({ id, link_token }) => {
      const row = byId.get(id);
      if (!row || 'error' in row) return false;
      if ('link_token' in row) return row.link_token === link_token;
      const destination = citationUrl(row.link);
      if (destination && !isGoogleRedirect(destination)) resolved.set(link_token, destination);
      return false;
    });
    if (!batch.length || requests === 2) break;
    const seconds = data.retry_after;
    if (typeof seconds !== 'number' || !Number.isFinite(seconds) || seconds < 0 || seconds > 10) break;
    if (seconds) await delay(seconds * 1000);
  }

  let resolvedRows = 0;
  const items = input.map((row: unknown, i: number) => {
    const token = rowTokens.get(i);
    const link = token && resolved.get(token);
    if (!link) return row;
    resolvedRows++;
    return { ...obj(row), link };
  });
  return { items, receipt: { wrappedRows, resolvedRows, unresolvedRows: wrappedRows - resolvedRows,
    attemptedTokens: tokens.size, freeLookupRequests: requests } };
}
