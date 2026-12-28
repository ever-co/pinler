// SPDX-License-Identifier: Apache-2.0
// The calls of the account pages, in the words of the server: the sign-in methods of a person and their integration
// keys. A scene says how old the session is and which read fails.

type Answer = { status: number; value: unknown };

export interface Method {
  id: string;
  providerId: string;
  canDisconnect: boolean;
}

export interface KeyRecord {
  id: string;
  name: string;
  scope: 'read' | 'research';
  createdAt: string;
  expiresAt: string;
  revokedAt: string | null;
}

export interface AccountState {
  methods: Method[];
  keys: KeyRecord[];
  /** The session began more than 15 minutes ago: a change asks to sign in again. */
  stale?: boolean;
  /** The session ended: every call is refused as for nobody. */
  ended?: boolean;
  /** How many reads fail before one succeeds. */
  failingReads?: number;
}

const day = 24 * 60 * 60 * 1000;
const refusal = (status: number, code: string, message: string): Answer => ({ status, value: { status, code, message } });
const ok = (value: unknown, status = 200): Answer => ({ status, value });

const ended = () => refusal(401, 'UNAUTHORIZED', 'Sign in with your verified account.');
const old = () => refusal(403, 'SESSION_NOT_FRESH', 'Sign in again to change your account settings.');

export const accountAddresses = [
  '/api/auth/list-accounts',
  '/api/auth/unlink-account',
  '/api/auth/link-social',
  '/api/auth/integration-keys',
  '/api/auth/create-integration-key',
  '/api/auth/revoke-integration-key',
];

function read(state: AccountState, value: unknown): Answer {
  if ((state.failingReads ?? 0) > 0) {
    state.failingReads = (state.failingReads ?? 0) - 1;
    return refusal(503, 'SERVICE_UNAVAILABLE', 'The account service is unavailable.');
  }
  return ok(value);
}

function unlink(state: AccountState, body: Record<string, unknown>): Answer {
  const method = state.methods.find(({ id }) => id === body.accountId);
  if (!method) return refusal(404, 'NOT_FOUND', 'This sign-in method was not found.');
  if (state.methods.length === 1) return refusal(409, 'LAST_SIGN_IN_METHOD', 'Keep one available sign-in method.');
  state.methods = state.methods.filter((row) => row !== method);
  return ok({ status: true });
}

/** The provider sends the person back: Ever ID connects, any other provider refuses at its end. */
function link(state: AccountState, body: Record<string, unknown>): Answer {
  if (body.callbackURL !== '/account/sign-in' || body.errorCallbackURL !== '/account/sign-in?error=link') {
    return refusal(400, 'BAD_REQUEST', 'Use a destination on this workspace.');
  }
  if (body.provider !== 'ever-id') return ok({ url: body.errorCallbackURL, redirect: false });
  state.methods.push({ id: `method-${state.methods.length + 1}`, providerId: 'ever-id', canDisconnect: true });
  return ok({ url: body.callbackURL, redirect: false });
}

function issue(state: AccountState, body: Record<string, unknown>): Answer {
  const name = typeof body.name === 'string' ? body.name.trim() : '';
  const days = body.expiresInDays;
  const validDays = typeof days === 'number' && Number.isInteger(days) && days >= 1 && days <= 365;
  const validScope = body.scope === 'read' || body.scope === 'research';
  if (!name || name.length > 80 || !validDays || !validScope) {
    return refusal(400, 'BAD_REQUEST', 'Enter a name of 1–80 characters, a read or research scope and 1–365 days.');
  }
  const now = Date.now();
  const record: KeyRecord = {
    id: `00000000-0000-4000-8000-${String(state.keys.length + 1).padStart(12, '0')}`,
    name,
    scope: body.scope as KeyRecord['scope'],
    createdAt: new Date(now).toISOString(),
    expiresAt: new Date(now + days * day).toISOString(),
    revokedAt: null,
  };
  state.keys.unshift(record);
  return ok({ key: `pnl_made_up_${state.keys.length}_for_the_tests_only`, record }, 201);
}

function revoke(state: AccountState, body: Record<string, unknown>): Answer {
  const key = state.keys.find(({ id }) => id === body.id);
  if (!key) return refusal(400, 'BAD_REQUEST', 'Supply an integration key identifier.');
  key.revokedAt ??= new Date().toISOString();
  return ok({ done: true });
}

/** Answers one call of the account pages, or nothing when it is none of theirs. */
export function answerAccount(state: AccountState, call: string, body: Record<string, unknown>): Answer | undefined {
  const isChange = call.startsWith('POST ');
  const known = accountAddresses.some((address) => call.endsWith(` ${address}`));
  if (!known) return undefined;
  if (state.ended) return ended();
  if (isChange && state.stale) return old();
  switch (call) {
    case 'GET /api/auth/list-accounts':
      return read(state, state.methods);
    case 'POST /api/auth/unlink-account':
      return unlink(state, body);
    case 'POST /api/auth/link-social':
      return link(state, body);
    case 'GET /api/auth/integration-keys':
      return read(state, state.keys);
    case 'POST /api/auth/create-integration-key':
      return issue(state, body);
    case 'POST /api/auth/revoke-integration-key':
      return revoke(state, body);
    default:
      return refusal(405, 'METHOD_NOT_ALLOWED', 'Method not allowed.');
  }
}
