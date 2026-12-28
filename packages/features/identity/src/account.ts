// SPDX-License-Identifier: Apache-2.0
// Where a sign-in comes back to, and where a browser may go to sign in elsewhere.
import { text } from './texts/texts.ts';

const signInMarks = ['code', 'state', 'token', 'error', 'error_description', 'authError'];

/** The address to come back to after a sign-in: this one, without what a sign-in left in its query. */
export function returnPath(location: Location = window.location): string {
  const url = new URL(location.href);
  for (const mark of signInMarks) url.searchParams.delete(mark);
  if (url.pathname.startsWith('//')) return '/';
  return url.pathname + url.search + url.hash;
}

/** The door from the website: whoever signs in there goes into the workspace. */
export function signedInDestination(location: Location = window.location): string {
  if (location.pathname === '/account/sign-in') return '/';
  return returnPath(location);
}

const localHosts = ['localhost', '127.0.0.1', '[::1]'];

/** The address of a provider the server named, refused when a browser should not go there. */
export function providerDestination(value: unknown, origin: string = window.location.origin): string {
  if (typeof value !== 'string' || !value) throw new Error(text('providerUnavailable'));
  const url = new URL(value, origin);
  const local = localHosts.includes(url.hostname);
  const secure = url.protocol === 'https:' || (url.protocol === 'http:' && local);
  if (url.username || url.password || !secure) throw new Error(text('providerAddressInvalid'));
  return url.href;
}
