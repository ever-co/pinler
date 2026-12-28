import type { NextRequest } from 'next/server';
import { callApi, errorResponse } from '../../../lib/api-server';
import { readBoundedText } from '../../../lib/bounded-body.mjs';
import { demoAccessKey, demoSecret, readDemo } from '../../../lib/demo.mjs';
import { sameOrigin } from '../../../lib/server-session.mjs';
import { workspaceSession } from '../../../lib/workspace-session';

// Opens the workspace of one demo role in a single click. Only a demo installation answers.
export async function POST(request: NextRequest) {
  const secret = demoSecret();
  if (!secret) return errorResponse('This workspace has no demo.', 404);
  if (!sameOrigin(request)) return errorResponse('Invalid request origin.', 403);
  const raw = await readBoundedText(request.body, 1024);
  if (raw === null) return errorResponse('Demo request too large.', 413);
  let role: unknown;
  try { role = JSON.parse(raw)?.role; } catch { /* Validated below. */ }
  const demo = await readDemo();
  if (!demo) return errorResponse('The demo is unavailable. Try again in a minute.', 503);
  const chosen = demo.roles.find((item) => item.id === role);
  if (!chosen) return errorResponse('Choose one of the demo roles.', 400);
  const token = demoAccessKey(secret, chosen.id);
  try {
    const result = await callApi('projects', token);
    if (!result.ok) return errorResponse('The demo is unavailable. Try again in a minute.', 503);
    return workspaceSession(request, token);
  } catch {
    return errorResponse('The demo is unavailable. Try again in a minute.', 503);
  }
}
