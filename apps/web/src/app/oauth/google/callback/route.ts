import { NextRequest, NextResponse } from 'next/server';
import { callApi } from '../../../../lib/api-server';
import { browserCredential, credentialBinding } from '../../../../lib/browser-auth';
import { readGrant, oauthCookie } from '../../../../lib/provider-oauth.mjs';

export async function GET(request: NextRequest) {
  const origin = new URL(process.env.PINLER_PUBLIC_URL || request.url).origin;
  const params = request.nextUrl.searchParams;
  const token = browserCredential(request.cookies);
  const session = token && credentialBinding(token, request.cookies);
  const state = params.get('state');
  const grant = readGrant({ cookie: request.cookies.get(oauthCookie)?.value, session, state });
  const target = new URL(grant?.path || '/providers', origin);
  let status = 'expired';
  if (grant) {
    // The active credential must match the browser that started consent.
    const code = params.get('code');
    if (params.has('error')) status = 'cancelled';
    else if (token && code) {
      try {
        const result = await callApi('providers/' + grant.provider + '/oauth/complete', token, {
          method: 'POST',
          body: JSON.stringify({ state, code })
        });
        status = result.ok ? 'connected' : 'failed';
      } catch {
        status = 'failed';
      }
    }
    target.hash = 'provider-' + grant.provider;
  }
  target.searchParams.set('connection', status);
  const response = NextResponse.redirect(target, 303);
  response.headers.set('Cache-Control', 'no-store');
  response.headers.set('Referrer-Policy', 'no-referrer');
  response.cookies.set(oauthCookie, '', { path: '/oauth/google/callback', httpOnly: true, sameSite: 'lax', maxAge: 0 });
  return response;
}
