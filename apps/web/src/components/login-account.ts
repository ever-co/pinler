import type { LegalPages } from '../lib/legal-pages';

export type LoginMethods = {
  everId: boolean;
  emailPassword: boolean;
  magicLink: boolean;
  social: Array<'google' | 'github' | 'facebook' | 'linkedin'>;
  legal?: LegalPages;
};

export function returnPath() {
  const url = new URL(window.location.href);
  for (const key of ['code', 'state', 'token', 'error', 'error_description', 'authError'])
    url.searchParams.delete(key);
  return url.pathname.startsWith('//') ? '/' : url.pathname + url.search + url.hash;
}

export class AccountError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly status?: number
  ) {
    super(message);
  }
}

export async function accountRequest(action: string, body?: Record<string, unknown>, signal?: AbortSignal) {
  const response = await fetch('/api/auth/' + action, {
    method: body === undefined ? 'GET' : 'POST',
    credentials: 'same-origin',
    cache: 'no-store',
    headers: body === undefined ? undefined : { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
    signal
  });
  const data = await response.json().catch(() => null);
  if (!response.ok) {
    throw new AccountError(
      typeof data?.code === 'string' ? data.code : '',
      typeof data?.message === 'string' ? data.message : 'The request could not be completed.',
      response.status
    );
  }
  return data;
}

export function providerDestination(value: unknown) {
  if (typeof value !== 'string' || !value) throw new Error('The sign-in provider is unavailable.');
  const url = new URL(value, window.location.origin);
  const local = ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname);
  if (
    url.username ||
    url.password ||
    (url.protocol !== 'https:' && !(url.protocol === 'http:' && local))
  ) {
    throw new Error('The sign-in provider returned an invalid address.');
  }
  return url.href;
}
