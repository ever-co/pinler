import { randomBytes } from 'node:crypto';
import { fetchPublic } from './crawler.js';
import { postPublic, type PinnedAgentOptions } from './outbound.js';

// One endpoint shares each submission with every search engine that takes part in IndexNow.
export const indexNowEndpoint = 'https://api.indexnow.org/indexnow';

export function newIndexNowKey() {
  return randomBytes(16).toString('hex');
}

// The key file sits at the root of the site, so it covers every address on that host.
export function indexNowKeyLocation(siteOrigin: string, key: string) {
  return new URL('/' + key + '.txt', siteOrigin).href;
}

export interface IndexNowSubmission {
  host: string;
  key: string;
  keyLocation: string;
  urlList: string[];
}

export interface IndexNowOptions extends PinnedAgentOptions {
  endpoint?: string;
  signal?: AbortSignal;
  timeoutMs?: number;
}

export async function submitToIndexNow(submission: IndexNowSubmission, options: IndexNowOptions = {}) {
  const { endpoint = indexNowEndpoint, ...sending } = options;
  const headers = { 'content-type': 'application/json; charset=utf-8' };
  return postPublic(new URL(endpoint), JSON.stringify(submission), { ...sending, headers });
}

export interface IndexNowOutcome {
  accepted: boolean;
  retry: boolean;
  message: string | null;
}

// What each answer of the protocol means for the addresses that were sent. A missing key file is worth
// trying again, because the site owner may put it in place after the first attempt.
export function indexNowOutcome(status: number, keyLocation: string): IndexNowOutcome {
  const accepted = status === 200 || status === 202;
  if (accepted) return { accepted, retry: false, message: null };
  if (status === 403) {
    return { accepted, retry: true, message: 'The search engines did not find the key at ' + keyLocation + '.' };
  }
  if (status === 422) {
    return { accepted, retry: false, message: 'The search engines refused the address: it is not on the host of the key.' };
  }
  if (status === 400) return { accepted, retry: false, message: 'The search engines refused the request as malformed.' };
  if (status === 429) return { accepted, retry: true, message: 'The search engines asked Pinler to send less often.' };
  return { accepted, retry: true, message: 'IndexNow answered ' + status + '.' };
}

export interface KeyFileCheck {
  found: boolean;
  message: string;
}

type KeyFileReader = (url: URL, domain: string, options: { accept: string }) =>
  Promise<{ status: number; body: string }>;

function unreachable(keyLocation: string, error: unknown) {
  const message = error instanceof Error ? error.message : '';
  if (message.includes('public internet addresses')) return message;
  return 'Pinler could not reach ' + keyLocation + '.';
}

// Reads the key file the way a search engine does: the address answers 200 itself and holds the key.
export async function checkIndexNowKey(keyLocation: string, key: string, domain: string,
  read: KeyFileReader = fetchPublic): Promise<KeyFileCheck> {
  let response: { status: number; body: string };
  try {
    response = await read(new URL(keyLocation), domain, { accept: 'text/plain' });
  } catch (error) {
    return { found: false, message: unreachable(keyLocation, error) };
  }
  if (response.status !== 200) {
    return { found: false, message: keyLocation + ' answered ' + response.status + '. It must answer 200 with the key.' };
  }
  if (response.body.trim() !== key) {
    return { found: false, message: keyLocation + ' answers, but the file does not hold the key.' };
  }
  return { found: true, message: 'The key file is in place.' };
}
