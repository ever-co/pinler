import { z } from 'zod';
import {
  httpUrl,
  matchesHost,
  projectHost,
  type Context,
  type Input,
  type Observation,
  type Result,
} from './contracts.js';

export const record = z.record(z.string(), z.unknown());
export type Row = Record<string, unknown>;
export const rows = (value: unknown): Row[] =>
  Array.isArray(value)
    ? value.filter((r): r is Row => typeof r === 'object' && r !== null && !Array.isArray(r))
    : [];
export const obj = (v: unknown): Row =>
  typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Row) : {};
export const str = (v: unknown): string => (typeof v === 'string' ? v : '');
export const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
// The search supplier stamps each search as "2026-12-08 09:00:00 UTC".
export function receiptTime(metadata: Row): string | undefined {
  const timestamp = str(metadata.created_at).replace(/^(\d{4}-\d\d-\d\d) (\d\d:\d\d:\d\d) UTC$/, '$1T$2Z');
  const date = z.iso.datetime({ offset: true }).safeParse(timestamp);
  if (!date.success) return undefined;
  return date.data;
}
export function searchCountry(input: Input, ctx: Context) {
  let country = ctx.market;
  if (typeof input.country === 'string' && input.country !== '') country = input.country;
  if (!/^[a-z]{2}$/i.test(country)) return null;
  return country.toLowerCase();
}
export function safeLink(v: unknown): string | undefined {
  try {
    return httpUrl(v).href;
  } catch {
    return undefined;
  }
}
export function isGoogleRedirect(link: string): boolean {
  const { hostname, pathname } = new URL(link);
  return matchesHost(hostname.replace(/\.$/u, ''), 'google.com') && (pathname === '/goto' || pathname === '/url');
}
// Carries the status of a refused request, so a caller can tell a refused sign-in from an outage.
export class HttpStatusError extends Error {
  constructor(message: string, readonly status: number) {
    super(message);
  }
}
export async function jsonRequest(url: URL | string, init: RequestInit, source: string, timeoutMs = 90_000): Promise<Row> {
  const response = await fetch(url, { ...init, redirect: 'error', signal: AbortSignal.timeout(timeoutMs) });
  if (!response.ok)
    throw new HttpStatusError(
      source + ' returned HTTP ' + response.status + '. Verify the connection, quota and input.',
      response.status,
    );
  return record.parse(await response.json());
}
export function ranks(ctx: Context, keyword: string, organic: Observation[], details: Row, suppliedRows: number | null): Result {
  const domain = projectHost(ctx).replace(/\.$/u, '');
  // Supplier redirect URLs preserve the returned row, but don't identify its publisher.
  const inspected = organic.filter(row => row.url && !isGoogleRedirect(row.url));
  const owned = inspected.filter(row => matchesHost(new URL(row.url!).hostname.replace(/\.$/u, ''), domain));
  const ranked = owned.filter(row => typeof row.value === 'number' && Number.isSafeInteger(row.value) &&
    row.value > 0 && row.value <= 2147483647);
  const best = ranked.reduce<Observation | undefined>((top, row) =>
    !top || Number(row.value) < Number(top.value) ? row : top, undefined);
  const match = best ?? owned[0];
  const complete = suppliedRows !== null && suppliedRows === inspected.length;
  let state = 'result coverage unavailable';
  if (match) state = 'found';
  else if (complete) state = inspected.length ? 'not in returned results' : 'empty result list';
  else if (inspected.length) state = 'partial result list';
  return {
    observations: [
      {
        kind: 'rank',
        label: keyword,
        value: best?.value ?? null,
        url: match?.url,
        details: { ...details, returned: inspected.length, suppliedRows, state },
      },
      ...organic,
    ],
    recommendations:
      state === 'not in returned results'
        ? [
            {
              title: 'Review the pages ranking for this query',
              reason:
                'The project domain did not appear among the returned organic results. Compare the leading pages and search intent.',
              evidence: [0, 1],
            },
          ]
        : [],
  };
}
