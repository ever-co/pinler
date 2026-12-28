// SPDX-License-Identifier: Apache-2.0
// The sign-in calls of the stand-in, in the words of the server. One person is known: ana@example.com, whose password
// is `twelve chars ok`; una@example.com signed up and has not opened the proof mail yet. The reset link of the tests
// is `reset-token-0001`; `busy-token-0003` was tried too often, and any other is spent.
import { createHash } from 'node:crypto';
import type { Boot } from '@ever-pinler/runtime-web-client';
import { type AccountState, answerAccount } from './accounts.ts';

type Answer = { status: number; value: unknown };

export const knownPassword = 'twelve chars ok';
export const resetToken = 'reset-token-0001';
/** A link tried too often from this network: the server asks to wait. */
export const busyToken = 'busy-token-0003';

/** Where somebody who tried the demo makes an account. */
export const demoSignUp = 'https://app.example.com/account/sign-in?mode=signup';

/** What each demo role does, as `GET /api/v1/demo` says it. */
const roleTexts: Record<string, string> = {
  owner: 'Every setting and every project of the workspace.',
  editor: 'Research and plans, without the settings.',
};

const refusal = (status: number, code: string, message: string): Answer => ({ status, value: { status, code, message } });
const ok = (value: unknown): Answer => ({ status: 200, value });

export interface IdentityState {
  /** The calls the server received, without passwords or tokens: the tests read what was asked. */
  calls: string[];
  /** The sign-in methods and integration keys of the person signed in. */
  account: AccountState;
  /** Where a person may start without an account. */
  start?: StartState;
}

export interface StartState {
  /** The refusals before a start is let through. */
  refusals: Answer[];
}

const challenge = 'v1.1796000000000.made-up-challenge.signature';
const zeroBits = 8;
const day = 24 * 60 * 60 * 1000;

/** The sentences of the server for a start it refuses. */
export const startRefusals = {
  network: refusal(429, 'ANONYMOUS_START_LIMIT', 'Too many new workspaces from this network. Sign in, or try again later.'),
  // A refusal without words, as a proxy in front of the server may give.
  silent: { status: 503, value: undefined },
};

function isSolved(body: Record<string, unknown>): boolean {
  const digest = createHash('sha256').update(`${body.challenge}:${body.proof}`).digest();
  return body.challenge === challenge && digest.readUInt8(0) >> (8 - zeroBits) === 0;
}

function startVisit(state: IdentityState, boot: Boot, body: Record<string, unknown>): Answer {
  if (!isSolved(body)) return refusal(400, 'bad_request', 'Start again from the home page.');
  if (boot.session !== 'none') return ok({ status: 'existing' });
  const refused = state.start?.refusals.shift();
  if (refused) return refused;
  const expiresAt = new Date(Date.now() + 7 * day).toISOString();
  boot.session = 'account';
  boot.member = { role: 'owner' };
  boot.visitor = { expiresAt };
  return { status: 201, value: { status: 'created', expiresAt } };
}

/** Starting without an account. An installation that does not offer it answers 404 to both calls. */
function answerStart(state: IdentityState, boot: Boot, method: string, body: Record<string, unknown>): Answer {
  if (!state.start) {
    return refusal(404, 'not_found', 'Starting without an account is unavailable. Sign in or create an account.');
  }
  if (method === 'GET') return ok({ challenge, bits: zeroBits });
  return startVisit(state, boot, body);
}

export const isIdentityAddress = (path: string) =>
  path.startsWith('/api/auth/') || path === '/api/demo-session' || path === '/api/v1/demo';

function signIn(boot: Boot, body: Record<string, unknown>): Answer {
  if (body.email === 'una@example.com') return refusal(403, 'EMAIL_NOT_VERIFIED', 'Email not verified');
  if (body.email !== 'ana@example.com' || body.password !== knownPassword) {
    return refusal(401, 'INVALID_EMAIL_OR_PASSWORD', 'Invalid email or password');
  }
  boot.session = 'account';
  boot.member = { role: 'owner' };
  delete boot.visitor;
  return ok({ redirect: false });
}

function socialSignIn(body: Record<string, unknown>): Answer {
  // A failed return comes back to the same page with a mark, as the server asks.
  const failure = new URL(String(body.callbackURL), 'http://stand-in.test');
  failure.searchParams.set('error', 'sign_in_failed');
  if (body.errorCallbackURL !== failure.pathname + failure.search + failure.hash) {
    return refusal(400, 'bad_request', 'Use a destination on this workspace.');
  }
  // A provider at an address no browser should open: the card refuses to go there.
  if (body.provider === 'github') return ok({ url: 'http://id.example.test/authorize', redirect: false });
  return refusal(404, 'PROVIDER_NOT_FOUND', 'Provider not found');
}

function signUp(body: Record<string, unknown>): Answer {
  // The old server said so for a known address; the card answers as for any other.
  if (body.email === 'ana@example.com') return refusal(422, 'USER_ALREADY_EXISTS', 'User already exists');
  return ok({ token: null, user: null });
}

function openRole(boot: Boot, body: Record<string, unknown>): Answer {
  const role = boot.signIn.demoRoles.find(({ id }) => id === body.role);
  if (!role) return refusal(400, 'bad_request', 'Choose one of the demo roles.');
  boot.session = 'key';
  boot.demo = { role: role.label, resetHours: 6, signUpUrl: demoSignUp };
  return ok({});
}

function demoOffer(boot: Boot): Answer {
  if (boot.signIn.demoRoles.length === 0) return refusal(404, 'not_found', 'This workspace has no demo.');
  const roles = boot.signIn.demoRoles.map((role) => ({ ...role, description: roleTexts[role.id] ?? '' }));
  return ok({ resetHours: 6, roles });
}

/** Answers one sign-in call. */
export function answerIdentity(state: IdentityState, boot: Boot, method: string, path: string, body: Record<string, unknown>) {
  const call = `${method} ${path}`;
  state.calls.push(call);
  const forAccount = answerAccount(state.account, call, body);
  if (forAccount) return forAccount;
  if (path === '/api/auth/anonymous') return answerStart(state, boot, method, body);
  switch (call) {
    case 'POST /api/auth/sign-in/email':
      return signIn(boot, body);
    case 'POST /api/auth/sign-up/email':
      return signUp(body);
    case 'POST /api/auth/sign-in/magic-link':
      // A refusal without words, as a proxy in front of the server may give.
      if (body.email === 'quiet@example.com') return { status: 503, value: undefined };
      return ok({ status: true });
    case 'POST /api/auth/request-password-reset':
      return ok({ status: true });
    case 'POST /api/auth/reset-password':
      if (body.token === busyToken) return refusal(429, 'too_many_requests', 'Too many requests. Please try again later.');
      if (body.token !== resetToken) return refusal(400, 'INVALID_TOKEN', 'Invalid token');
      return ok({ status: true });
    case 'POST /api/auth/sign-in/social':
      return socialSignIn(body);
    case 'POST /api/demo-session':
      return openRole(boot, body);
    case 'GET /api/v1/demo':
      return demoOffer(boot);
    default:
      return refusal(404, 'not_found', 'Unknown operation.');
  }
}
