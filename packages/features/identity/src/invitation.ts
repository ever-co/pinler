// SPDX-License-Identifier: Apache-2.0
// The link of an invitation. Its token stands after `#`, the part of an address a browser never sends, so no log of a
// server holds it. The page that reads it takes it out of the address at once.
import { isInvitationToken, keptInvitation } from '@ever-pinler/runtime-web-client';

const invitationPath = '/join';

/** The address to send to the person who is invited. */
export function invitationLink(origin: string, token: string): string {
  return `${origin}${invitationPath}#${token}`;
}

/** The token in the last part of an address, or nothing when that part is no token. */
export function invitationToken(fragment: string): string | undefined {
  const token = fragment.replace(/^#/, '');
  return isInvitationToken(token) ? token : undefined;
}

/**
 * The invitation of this address, or the one kept before a sign-in. Whatever stands after `#` leaves the address, also a
 * token that was copied badly: a sign-in sends the address it comes back to, and nearly a token is still a secret.
 */
export function takeInvitation(): string | undefined {
  const { hash, pathname, search } = window.location;
  if (!hash) return keptInvitation();
  window.history.replaceState(window.history.state, '', pathname + search);
  return invitationToken(hash);
}
