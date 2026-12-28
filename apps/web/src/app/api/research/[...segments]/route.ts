import { NextRequest, NextResponse } from 'next/server';
import { callApi, errorResponse } from '../../../../lib/api-server';
import { approvedPath, forwardedQueryKeys, sameOrigin } from '../../../../lib/server-session.mjs';
import { browserCredential } from '../../../../lib/browser-auth';

type Context = { params: Promise<{ segments: string[] }> };

async function proxy(request: NextRequest, context: Context) {
  const { segments } = await context.params;
  if (!approvedPath(request.method, segments)) return errorResponse('Unknown operation.', 404);
  if (request.method !== 'GET' && !sameOrigin(request)) return errorResponse('Invalid request origin.', 403);
  const token = browserCredential(request.cookies);
  if (!token) return errorResponse('Reconnect to your workspace.', 401);

  try {
    const idempotencyKey = request.headers.get('idempotency-key');
    const headers: Record<string, string> = {};
    if (idempotencyKey && /^[a-zA-Z0-9-]{1,100}$/.test(idempotencyKey)) headers['Idempotency-Key'] = idempotencyKey;
    const query = new URLSearchParams();
    for (const key of forwardedQueryKeys(request.method, segments)) {
      const value = request.nextUrl.searchParams.get(key);
      if (value !== null) query.set(key, value);
    }
    const path = segments.join('/') + (query.size ? '?' + query.toString() : '');
    const upstream = await callApi(path, token, {
      method: request.method,
      headers,
      body: request.method === 'GET' ? undefined : await request.text()
    });
    if (!upstream.headers.get('content-type')?.includes('application/json')) {
      return errorResponse('The research API returned an unexpected response.', 502);
    }
    return new NextResponse(upstream.body, {
      status: upstream.status,
      headers: { 'Content-Type': 'application/json', 'Cache-Control': 'no-store' }
    });
  } catch {
    return errorResponse('Unable to reach the research API.', 503);
  }
}
export { proxy as GET, proxy as POST, proxy as PUT, proxy as PATCH, proxy as DELETE };
