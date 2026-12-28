import { NextRequest, NextResponse } from 'next/server';
import { callApi, errorResponse } from '../../../lib/api-server';
import { readBoundedText } from '../../../lib/bounded-body.mjs';
import { browserCredential } from '../../../lib/browser-auth';
import { sameOrigin, secureCookie } from '../../../lib/server-session.mjs';
import { isWorkspaceName, workspaceCookie, workspaceCookieSeconds } from '../../../lib/workspace-choice.mjs';

type WorkspaceChoice = { tenant: string; role: 'owner' | 'editor' | 'viewer'; ownerName: string | null; ownerEmail: string | null };
const noStore = { 'cache-control': 'no-store' };

// Lists the person's workspaces without naming one, so a workspace they left cannot refuse the request.
async function personalView(session: string) {
  const own = { session };
  const [member, list] = await Promise.all([callApi('auth/session', own), callApi('workspaces', own)]);
  if (!member.ok || !list.ok) return null;
  const { userId } = (await member.json()) as { userId: string };
  const workspaces = (await list.json()) as WorkspaceChoice[];
  return { userId, workspaces };
}

function signedInSession(request: NextRequest) {
  const credential = browserCredential(request.cookies);
  if (!credential || typeof credential === 'string') return null;
  return credential;
}

export async function GET(request: NextRequest) {
  const credential = signedInSession(request);
  if (!credential) return errorResponse('Sign in with your account to see your workspaces.', 401);
  try {
    const view = await personalView(credential.session);
    if (!view) return errorResponse('Your workspaces could not be loaded. Try again.', 502);
    const chosen = view.workspaces.find((workspace) => workspace.tenant === credential.workspace);
    const stale = credential.workspace !== undefined && !chosen;
    const current = chosen ?? view.workspaces[0]!;
    const response = NextResponse.json({ userId: view.userId, current: current.tenant, workspaces: view.workspaces, cleared: stale },
      { headers: noStore });
    if (stale) response.cookies.delete(workspaceCookie);
    return response;
  } catch {
    return errorResponse('Unable to reach the research API.', 503);
  }
}

export async function POST(request: NextRequest) {
  if (!sameOrigin(request)) return errorResponse('Invalid request origin.', 403);
  const credential = signedInSession(request);
  if (!credential) return errorResponse('Sign in with your account to switch workspaces.', 401);
  const raw = await readBoundedText(request.body, 1024);
  let asked: unknown;
  if (raw !== null) {
    try { asked = JSON.parse(raw)?.tenant; } catch { /* Validated below. */ }
  }
  if (!isWorkspaceName(asked)) return errorResponse('Choose one of your workspaces.', 400);
  const tenant = String(asked);
  try {
    const view = await personalView(credential.session);
    if (!view) return errorResponse('Your workspaces could not be loaded. Try again.', 502);
    const index = view.workspaces.findIndex((workspace) => workspace.tenant === tenant);
    if (index < 0) return errorResponse('You are not a member of this workspace.', 403);
    const response = NextResponse.json({ current: tenant }, { headers: noStore });
    if (index === 0) {
      response.cookies.delete(workspaceCookie);
      return response;
    }
    response.cookies.set(workspaceCookie, tenant, { httpOnly: true, sameSite: 'lax', secure: secureCookie(request.url),
      path: '/', maxAge: workspaceCookieSeconds });
    return response;
  } catch {
    return errorResponse('Unable to reach the research API.', 503);
  }
}
