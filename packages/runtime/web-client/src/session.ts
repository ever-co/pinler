// SPDX-License-Identifier: Apache-2.0
import { call } from '@ever-pinler/runtime-api-client';
import { forgetInvitation } from './kept-invitation.ts';

/** Signs out. Nothing this person was given stays in the browser. The answer is the address to open next. */
export async function endSession(): Promise<string> {
  const answer = await call<{ url?: string } | null>('/api/session', { method: 'DELETE' });
  forgetInvitation();
  return answer?.url || '/';
}

/**
 * A refusal of a sign-in call, with the server's code, such as `EMAIL_NOT_VERIFIED`, and its sentence. The sentence is
 * empty when the server sent none, and the screen says it in its own words.
 */
export class SignInError extends Error {
  readonly code: string;
  readonly status: number;
  constructor(code: string, message: string, status: number) {
    super(message);
    this.name = 'SignInError';
    this.code = code;
    this.status = status;
  }
}

function member(value: unknown, name: 'code' | 'message'): string {
  if (!value || typeof value !== 'object') return '';
  const found = (value as Record<string, unknown>)[name];
  return typeof found === 'string' ? found : '';
}

async function readJson(response: Response): Promise<unknown> {
  try {
    return await response.json();
  } catch {
    return null;
  }
}

// These go out with `fetch` and not through the API client: a refused password or key answers 401, which here is no
// session that ended.
async function send<Answer>(address: string, method: 'GET' | 'POST', body?: Record<string, unknown>): Promise<Answer> {
  const init: RequestInit = { method, credentials: 'same-origin', cache: 'no-store' };
  if (body !== undefined) {
    init.headers = { 'Content-Type': 'application/json' };
    init.body = JSON.stringify(body);
  }
  const response = await fetch(address, init);
  const value = await readJson(response);
  if (!response.ok) throw new SignInError(member(value, 'code'), member(value, 'message'), response.status);
  return value as Answer;
}

/** Opens the session of a workspace key in this browser. */
export async function openKeySession(token: string): Promise<void> {
  await send('/api/session', 'POST', { token });
}

/** Opens the workspace of a role of the demo in this browser. */
export async function openDemoSession(role: string): Promise<void> {
  await send('/api/demo-session', 'POST', { role });
}

/** A call of the sign-in service: `sign-in/email`, `list-accounts` and so on. Without a body it reads. */
export function accountCall<Answer = unknown>(action: string, body?: Record<string, unknown>): Promise<Answer> {
  const method = body === undefined ? 'GET' : 'POST';
  return send<Answer>(`/api/auth/${action}`, method, body);
}
