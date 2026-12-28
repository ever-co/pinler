import { NextRequest, NextResponse } from 'next/server';
import { callApi, errorResponse } from '../../../../../lib/api-server';

const unavailable = 'Shared report is unavailable.';

// The token travels in the Authorization header only, so it never reaches a URL or a server log.
export async function GET(request: NextRequest, context: { params: Promise<{ projectId: string }> }) {
  const { projectId } = await context.params;
  const credential = /^Bearer (pssr_[A-Za-z0-9_-]{43})$/.exec(request.headers.get('authorization') ?? '');
  const knownProject = /^[a-f0-9-]{36}$/i.test(projectId);
  if (!credential || !knownProject) return errorResponse(unavailable, 404);
  const query = new URLSearchParams();
  for (const name of ['limit', 'offset']) {
    const value = request.nextUrl.searchParams.get(name);
    if (value !== null) query.set(name, value);
  }
  try {
    const res = await callApi('shared/submission-reports/' + projectId + '?' + query, credential[1], { method: 'GET' });
    if (!res.ok) return errorResponse(unavailable, res.status);
    return new NextResponse(res.body, {
      headers: { 'Content-Type': 'application/json', 'Cache-Control': 'private, no-store', 'Referrer-Policy': 'no-referrer' },
    });
  } catch {
    return errorResponse('Unable to reach the shared report.', 503);
  }
}
