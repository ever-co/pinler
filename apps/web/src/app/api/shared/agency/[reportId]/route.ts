import { NextRequest, NextResponse } from 'next/server';
import { callApi, errorResponse } from '../../../../../lib/api-server';

export async function GET(request: NextRequest, context: { params: Promise<{ reportId: string }> }) {
  const { reportId } = await context.params;
  const credential = /^Bearer (pshr_[A-Za-z0-9_-]{43})$/.exec(request.headers.get('authorization') ?? '');
  if (!credential || !/^[a-f0-9-]{36}$/i.test(reportId))
    return errorResponse('Shared report is unavailable.', 404);
  const query = new URLSearchParams();
  for (const name of ['limit', 'offset']) {
    const value = request.nextUrl.searchParams.get(name);
    if (value !== null) query.set(name, value);
  }
  try {
    const res = await callApi('shared/agency-reports/' + reportId + '?' + query, credential[1], { method: 'GET' });
    if (!res.ok) return errorResponse('Shared report is unavailable.', res.status);
    return new NextResponse(res.body, {
      headers: {
        'Content-Type': 'application/json',
        'Cache-Control': 'private, no-store',
        'Referrer-Policy': 'no-referrer',
      },
    });
  } catch {
    return errorResponse('Unable to reach the shared report.', 503);
  }
}
