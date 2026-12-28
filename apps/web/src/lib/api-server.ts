import { NextResponse } from 'next/server';
import type { BrowserCredential } from './browser-auth';

export function errorResponse(message: string, status: number) {
  return NextResponse.json({ message }, { status, headers: { 'cache-control': 'no-store' } });
}

function credentialHeaders(token: BrowserCredential): Record<string, string> {
  if (typeof token === 'string') return { Authorization: `Bearer ${token}` };
  const headers: Record<string, string> = { Authorization: `PinlerSession ${token.session}` };
  if (token.workspace) headers['X-Pinler-Workspace'] = token.workspace;
  return headers;
}

function apiAddress(path: string) {
  const base = (process.env.PINLER_API_URL || 'http://127.0.0.1:4310/v1').replace(/\/+$/, '');
  return `${base}/${path}`;
}

// For the routes anyone may read. It sends no credential, so it can never answer with workspace data.
export function readPublicApi(path: string) {
  return fetch(apiAddress(path), { cache: 'no-store', redirect: 'error', signal: AbortSignal.timeout(30_000) });
}

export function callApi(path: string, token: BrowserCredential, init: RequestInit = {}) {
  return fetch(apiAddress(path), {
    ...init,
    cache: 'no-store',
    redirect: 'error',
    headers: { ...init.headers, ...credentialHeaders(token), 'Content-Type': 'application/json' },
    signal: AbortSignal.timeout(90_000)
  });
}
