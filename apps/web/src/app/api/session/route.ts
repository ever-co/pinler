import { browserCredential, forwardAuth } from '../../../lib/browser-auth';
import { NextRequest, NextResponse } from 'next/server';
import { readBoundedText } from '../../../lib/bounded-body.mjs';
import { callApi, errorResponse } from '../../../lib/api-server';
import { cookieName, sameOrigin } from '../../../lib/server-session.mjs';
import { workspaceSession } from '../../../lib/workspace-session';
import { workspaceCookie } from '../../../lib/workspace-choice.mjs';

export async function POST(request: NextRequest) {
  if (!sameOrigin(request)) return errorResponse('Invalid request origin.', 403);
  const raw = await readBoundedText(request.body, 4096);
  if (raw === null) return errorResponse('Sign-in request too large.', 413);
  let token: unknown;
  try { token = JSON.parse(raw)?.token; } catch { /* Validated below. */ }
  if (typeof token !== 'string' || token.length < 32 || token.length > 512 || /[\r\n]/.test(token)) {
    return errorResponse('Enter a valid workspace access key.', 400);
  }
  try {
    const result = await callApi('projects', token);
    if ([401, 403].includes(result.status)) return errorResponse('This access key was rejected.', 401);
    if (!result.ok) return errorResponse('The research API is unavailable.', 503);
    return workspaceSession(request, token);
  } catch {
    return errorResponse('Unable to open the workspace. Check the web and API configuration.', 503);
  }
}

// Appended as raw headers: response.cookies rewrites every Set-Cookie line from its own list, which drops the
// expired account cookies forwardAuth copied from the API.
function expired(name: string) {
  return name + '=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT';
}

export async function DELETE(request: NextRequest) {
  if (!sameOrigin(request)) return errorResponse('Invalid request origin.', 403);
  const credential = browserCredential(request.cookies);
  const response = credential && typeof credential !== 'string'
    ? await forwardAuth(request, 'sign-out', JSON.stringify({ callbackURL: '/', disableRedirect: true }))
    : NextResponse.json({ connected: false });
  if (response.ok) {
    response.headers.append('set-cookie', expired(cookieName));
    response.headers.append('set-cookie', expired(workspaceCookie));
  }
  return response;
}
