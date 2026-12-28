// SPDX-License-Identifier: Apache-2.0
// The token of an invitation link while a person signs in, because a sign-in comes back without the last part of the
// address. Whoever holds it can join, so it stays here for an hour at most and goes when somebody signs out.
const storageKey = 'pinler.invitation';
const waitsFor = 60 * 60 * 1000;
const tokenShape = /^[A-Za-z0-9_-]{43}$/;

export const isInvitationToken = (value: unknown): value is string => typeof value === 'string' && tokenShape.test(value);

export function keepInvitation(token: string): void {
  try {
    window.localStorage.setItem(storageKey, JSON.stringify({ token, until: Date.now() + waitsFor }));
  } catch {
    // Private windows may refuse storage. The invitation still opens here, and a sign-in elsewhere loses it.
  }
}

/** Forgets the invitation: it was used or refused, the person does not want it, or they signed out. */
export function forgetInvitation(): void {
  try {
    window.localStorage.removeItem(storageKey);
  } catch {
    // Where nothing can be kept, nothing is there to forget.
  }
}

function read(): { token?: unknown; until?: unknown } {
  try {
    return JSON.parse(window.localStorage.getItem(storageKey) ?? '{}') ?? {};
  } catch {
    return {};
  }
}

/** The invitation that waits. One that waited too long is forgotten. */
export function keptInvitation(): string | undefined {
  const { token, until } = read();
  if (isInvitationToken(token) && typeof until === 'number' && until > Date.now()) return token;
  forgetInvitation();
  return undefined;
}
