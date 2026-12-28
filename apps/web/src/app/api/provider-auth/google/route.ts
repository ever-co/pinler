import { NextRequest, NextResponse } from 'next/server';
import { callApi, errorResponse } from '../../../../lib/api-server';
import { sameOrigin } from '../../../../lib/server-session.mjs';
import { browserCredential, credentialBinding } from '../../../../lib/browser-auth';
import { isGoogleSource, makeGrant, oauthCookie } from '../../../../lib/provider-oauth.mjs';

export async function POST(request: NextRequest) {
  if (!sameOrigin(request)) return errorResponse('Invalid request origin.', 403);
  const token = browserCredential(request.cookies);
  if (!token) return errorResponse('Reconnect to your workspace.', 401);
  const session = credentialBinding(token, request.cookies);
  const body = await request.json().catch(() => null);
  if (!isGoogleSource(body?.provider)) return errorResponse('Unknown Google integration.', 400);
  try {
    const upstream = await callApi('providers/' + body.provider + '/oauth/start', token, {
      method: 'POST',
      body: '{}'
    });
    if (!upstream.ok)
      return errorResponse('Google consent is unavailable. Check the integration settings.', upstream.status);
    const result = await upstream.json();
    const url = new URL(result.authorizationUrl);
    const state = url.searchParams.get('state');
    if (url.origin !== 'https://accounts.google.com' || !state)
      return errorResponse('Invalid authorization endpoint.', 502);
    const grant = makeGrant({
      provider: body.provider,
      session,
      state,
      returnTo: body.returnTo,
      expiresAt: result.expiresAt
    });
    const response = NextResponse.json({ authorizationUrl: url.href }, { headers: { 'cache-control': 'no-store' } });
    response.cookies.set(oauthCookie, grant, {
      path: '/oauth/google/callback',
      httpOnly: true,
      sameSite: 'lax',
      secure: process.env.NODE_ENV === 'production' || request.nextUrl.protocol === 'https:',
      maxAge: 600
    });
    return response;
  } catch {
    return errorResponse('Unable to begin Google authorization.', 502);
  }
}
