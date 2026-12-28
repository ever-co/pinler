import { matchesHost } from './contracts.js';
import { searchConsoleAccess } from './google.js';
import type { searchConsoleProperty } from './google-property.js';
import { HttpStatusError, obj, record, str, type Row } from './vendor-utils.js';

export const urlInspectionEndpoint = 'https://searchconsole.googleapis.com/v1/urlInspection/index:inspect';
const defaultTimeout = 30_000;
const refusedSignIn = 'Google refused the saved Search Console sign-in. Connect Search Console again, then check again.';

type Property = NonNullable<ReturnType<typeof searchConsoleProperty>>;

export interface UrlInspection {
  indexed: boolean;
  verdict: string;
  coverage: string | null;
  lastCrawlAt: string | null;
  link: string | null;
}

export interface InspectionOptions {
  signal?: AbortSignal;
  timeoutMs?: number;
}

// A failed inspection says whether asking again later can help.
export class InspectionError extends Error {
  constructor(message: string, readonly retry: boolean) {
    super(message);
    this.name = 'InspectionError';
  }
}

// A domain property covers every host under it. A URL-prefix property covers the addresses that start with it.
export function propertyCoversUrl(property: Property, address: URL) {
  if (property.prefix) return address.href.startsWith(property.prefix.href);
  return matchesHost(address.hostname, property.domain);
}

function signInError(error: unknown) {
  const outage = new InspectionError('Google could not be reached to renew the Search Console sign-in.', true);
  if (!(error instanceof HttpStatusError)) return outage;
  const refused = error.status === 400 || error.status === 401;
  if (refused) return new InspectionError(refusedSignIn, false);
  return outage;
}

type Access = NonNullable<ReturnType<typeof searchConsoleAccess>>;

// One request to Search Console, with what to say when Google refuses it.
export interface SearchConsoleCall {
  endpoint: string;
  body: unknown;
  rejected: string;
  limit: string;
}

function refusal(status: number, siteUrl: string, call: SearchConsoleCall) {
  if (status === 401) return new InspectionError(refusedSignIn, false);
  if (status === 403) {
    return new InspectionError('The connected Google account cannot read ' + siteUrl + ' in Search Console.', false);
  }
  if (status === 400) return new InspectionError(call.rejected, false);
  if (status === 429) return new InspectionError(call.limit, true);
  return new InspectionError('Search Console answered ' + status + '.', true);
}

function unreachable(error: unknown, timeoutMs: number) {
  const name = (error as { name?: string })?.name;
  if (name === 'TimeoutError') {
    return new InspectionError('Search Console did not answer within ' + timeoutMs / 1000 + ' seconds.', true);
  }
  return new InspectionError('Search Console could not be reached.', true);
}

function crawlTime(value: unknown) {
  const time = Date.parse(str(value));
  if (Number.isNaN(time)) return null;
  return new Date(time).toISOString();
}

// The report link opens Search Console itself, so anything else is dropped before it reaches a page.
function reportLink(value: unknown) {
  const link = URL.parse(str(value));
  if (!link) return null;
  const onSearchConsole = link.protocol === 'https:' && link.hostname === 'search.google.com';
  if (!onSearchConsole) return null;
  return link.href;
}

function inspection(body: Row): UrlInspection {
  const result = obj(body.inspectionResult);
  const status = obj(result.indexStatusResult);
  const verdict = str(status.verdict) || 'VERDICT_UNSPECIFIED';
  return {
    indexed: verdict === 'PASS',
    verdict,
    coverage: str(status.coverageState) || null,
    lastCrawlAt: crawlTime(status.lastCrawlTime),
    link: reportLink(result.inspectionResultLink),
  };
}

export function connectedProperty(credentials: Record<string, string>) {
  const access = searchConsoleAccess(credentials);
  if (!access) throw new InspectionError('Connect Search Console with a property, then check again.', false);
  return access;
}

// Sends one request with a fresh sign-in. The error says whether asking again later can help.
export async function askSearchConsole(access: Access, call: SearchConsoleCall,
  options: InspectionOptions = {}): Promise<Row> {
  let bearer: string;
  try {
    bearer = await access.token();
  } catch (error) {
    throw signInError(error);
  }
  const timeoutMs = options.timeoutMs ?? defaultTimeout;
  const timeout = AbortSignal.timeout(timeoutMs);
  let signal = timeout;
  if (options.signal) signal = AbortSignal.any([options.signal, timeout]);
  let response: Response;
  try {
    response = await fetch(call.endpoint, {
      method: 'POST',
      redirect: 'error',
      signal,
      headers: { authorization: 'Bearer ' + bearer, 'content-type': 'application/json' },
      body: JSON.stringify(call.body),
    });
  } catch (error) {
    if (options.signal?.aborted) throw error;
    throw unreachable(error, timeoutMs);
  }
  if (!response.ok) throw refusal(response.status, access.siteUrl, call);
  const parsed = record.safeParse(await response.json().catch(() => null));
  if (!parsed.success) throw new InspectionError('Search Console sent an answer Pinler could not read.', true);
  return parsed.data;
}

// Asks Search Console what Google knows about one address of the connected property.
export async function inspectUrl(credentials: Record<string, string>, address: string,
  options: InspectionOptions = {}): Promise<UrlInspection> {
  const access = connectedProperty(credentials);
  const target = new URL(address);
  if (!propertyCoversUrl(access.property, target)) {
    throw new InspectionError('The connected Search Console property ' + access.siteUrl + ' does not cover ' + address + '.',
      false);
  }
  const body = await askSearchConsole(access, {
    endpoint: urlInspectionEndpoint,
    body: { inspectionUrl: target.href, siteUrl: access.siteUrl },
    rejected: 'Search Console did not accept this address for ' + access.siteUrl + '.',
    limit: 'Search Console reached its inspection limit for ' + access.siteUrl + ' for now.',
  }, options);
  return inspection(body);
}
