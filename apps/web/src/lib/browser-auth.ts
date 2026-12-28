import type { NextRequest } from 'next/server';
import { NextResponse } from 'next/server';
import { isIP } from 'node:net';
import { callApi, errorResponse } from './api-server';
import { readBoundedText } from './bounded-body.mjs';
import { legalPages, type LegalPages } from './legal-pages';
import { cookieName, sameOrigin, unseal } from './server-session.mjs';
import { chosenWorkspace, workspaceCookie } from './workspace-choice.mjs';

export type Methods = { everId: boolean; emailPassword: boolean; magicLink: boolean; social: Array<'google' | 'github' | 'facebook' | 'linkedin'>; legal?: LegalPages };
type CookieJar = { get(name: string): { value: string } | undefined };
export const sessionNames = ['__Secure-pinler-id.session_token', 'pinler-id.session_token'];
export type BrowserCredential = string | { session: string; workspace?: string };
export function browserCredential(jar: CookieJar): BrowserCredential | null {
  for (const name of sessionNames) {
    const session = jar.get(name)?.value;
    if (session) return { session, workspace: chosenWorkspace(jar.get(workspaceCookie)?.value) };
  }
  return unseal(jar.get(cookieName)?.value);
}
// The same check as the workspace: a page with an ended session shows the sign-in and comes back after it.
export async function hasSession(jar: CookieJar) {
  const credential = browserCredential(jar);
  if (!credential) return false;
  if (typeof credential === 'string') return true;
  const session = await callApi('auth/session', credential).catch(() => null);
  return Boolean(session?.ok);
}

export function credentialBinding(credential: BrowserCredential, jar: CookieJar) {
  return typeof credential === 'string' ? jar.get(cookieName)?.value : 'account:' + credential.session;
}
export type WorkspaceMember = { visitor?: { expiresAt: string } };
// A visitor who started without an account has a real session with an expiry. An access key has no session to read.
export async function workspaceMember(credential: BrowserCredential): Promise<WorkspaceMember | null> {
  if (typeof credential === 'string') return {};
  const response = await callApi('auth/session', credential).catch(() => null);
  if (!response?.ok) return null;
  const member = await response.json().catch(() => null);
  const isVisitor = member?.anonymous === true && typeof member.expiresAt === 'string';
  if (!isVisitor) return {};
  return { visitor: { expiresAt: member.expiresAt } };
}
const apiBase = () => (process.env.PINLER_API_URL || 'http://127.0.0.1:4310/v1').replace(/\/+$/, '');
export async function signInMethods(): Promise<Methods> {
  const legal = legalPages();
  const empty: Methods = { everId: false, emailPassword: false, magicLink: false, social: [], legal };
  try {
    const response = await fetch(apiBase() + '/auth/methods', { cache: 'no-store', redirect: 'error', signal: AbortSignal.timeout(5000) });
    if (!response.ok) return empty;
    const cfg = await response.json();
    return { everId: cfg.everId === true, emailPassword: cfg.emailPassword === true, magicLink: cfg.magicLink === true,
      social: Array.isArray(cfg.social) ? cfg.social.filter((s: string) => ['google', 'github', 'facebook', 'linkedin'].includes(s)) : [], legal };
  } catch { return empty; }
}

// The API answers 404 here when the installation opens workspaces for accounts only.
export async function startOffered(): Promise<boolean> {
  const challenge = new URL('/api/auth/anonymous', apiBase());
  const response = await fetch(challenge, { cache: 'no-store', redirect: 'error', signal: AbortSignal.timeout(5000) }).catch(() => null);
  return Boolean(response?.ok);
}

const maxBodyBytes = 16_384;

export async function forwardAuth(request: NextRequest, path: string, body?: string) {
  const method = body !== undefined ? 'POST' : request.method;
  if (method === 'POST' && !sameOrigin(request)) return errorResponse('Invalid sign-in origin.', 403);
  const internal = new URL('/api/auth/' + path, apiBase());
  if (body === undefined) internal.search = request.nextUrl.search;
  const headers = new Headers();
  const cookies = (request.headers.get('cookie') || '').split(';').map(p => p.trim())
    .filter(p => /^(?:__Secure-)?pinler-id\.[A-Za-z0-9_.-]+=/.test(p)).join('; ');
  if (cookies) headers.set('cookie', cookies);
  for (const key of ['origin', 'user-agent', 'content-type']) {
    const value = request.headers.get(key);
    if (value) headers.set(key, value);
  }
  const ipHeader = process.env.PINLER_AUTH_CLIENT_IP_HEADER;
  const relay = process.env.PINLER_AUTH_RELAY_SECRET;
  const ip = ipHeader && request.headers.get(ipHeader);
  if (relay && relay.length >= 32 && ip && isIP(ip)) {
    headers.set('x-pinler-auth-relay', relay);
    headers.set('x-pinler-client-ip', ip);
  }
  if (method === 'POST') headers.set('content-type', 'application/json');
  try {
    if (Number(request.headers.get('content-length')) > maxBodyBytes) return errorResponse('Sign-in request too large.', 413);
    const payload = method === 'POST' ? body ?? await readBoundedText(request.body, maxBodyBytes) : undefined;
    if (payload === null) return errorResponse('Sign-in request too large.', 413);
    const upstream = await fetch(internal, { method, headers, body: payload, cache: 'no-store', redirect: 'manual', signal: AbortSignal.timeout(15000) });
    const response = new NextResponse(upstream.body, { status: upstream.status, headers: { 'Cache-Control': 'no-store', 'Referrer-Policy': 'no-referrer' } });
    for (const key of ['content-type', 'location', 'retry-after']) {
      const value = upstream.headers.get(key);
      if (value) response.headers.set(key, value);
    }
    for (const cookie of upstream.headers.getSetCookie()) response.headers.append('set-cookie', cookie);
    return response;
  } catch { return errorResponse('The sign-in service could not be reached.', 503); }
}
