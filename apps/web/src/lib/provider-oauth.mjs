import { createHash } from 'node:crypto';
import { seal, unseal } from './server-session.mjs';

export const oauthCookie = 'pinler_google_flow';
const hash = (value) => createHash('sha256').update(value).digest('base64url');
export const isGoogleSource = (value) => value === 'search-console' || value === 'google-analytics';

export function makeGrant({ provider, session, state, returnTo, expiresAt }, now = Date.now()) {
  const expires = Math.min(now + 10 * 60 * 1000, Date.parse(expiresAt));
  if (!isGoogleSource(provider) || !session || !state || !Number.isFinite(expires) || expires <= now)
    throw new Error('Invalid consent request.');
  const path =
    typeof returnTo === 'string' && /^\/projects\/[\w-]+\/providers$/.test(returnTo) ? returnTo : '/providers';
  return seal(JSON.stringify({ provider, state: hash(state), session: hash(session), expires, path }), now);
}
export function readGrant({ cookie, session, state }, now = Date.now()) {
  if (!cookie || !session || !state) return null;
  try {
    const grant = JSON.parse(unseal(cookie, now));
    if (
      grant &&
      grant.expires > now &&
      isGoogleSource(grant.provider) &&
      grant.state === hash(state) &&
      grant.session === hash(session)
    )
      return grant;
  } catch {
    /* Expired or invalid state cannot authorize a provider. */
  }
  return null;
}
