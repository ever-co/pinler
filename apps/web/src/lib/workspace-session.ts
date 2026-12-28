import { NextResponse, type NextRequest } from 'next/server';
import { sessionNames } from './browser-auth';
import { cookieName, lifetimeSeconds, seal, secureCookie } from './server-session.mjs';

// Opens the workspace a bearer key belongs to. Account cookies are cleared so the browser holds one credential.
export function workspaceSession(request: NextRequest, token: string) {
  const session = seal(token);
  const response = NextResponse.json({ connected: true }, { headers: { 'cache-control': 'no-store' } });
  for (const name of sessionNames) {
    response.cookies.set(name, '', { path: '/', httpOnly: true, sameSite: 'lax',
      secure: name.startsWith('__Secure-'), maxAge: 0 });
  }
  response.cookies.set(cookieName, session, {
    httpOnly: true,
    sameSite: 'lax',
    secure: secureCookie(request.url),
    path: '/',
    maxAge: lifetimeSeconds
  });
  return response;
}
