import { NextResponse } from 'next/server';
import { errorResponse, readPublicApi } from '../../../../lib/api-server';
import { isListingBadgeId } from '../../../../lib/submissions';

const unavailable = 'Listing badge is unavailable.';

// A README or a website loads this as an image, so it needs no session and may be kept for an hour.
export async function GET(_request: Request, context: { params: Promise<{ badgeId: string }> }) {
  const { badgeId } = await context.params;
  if (!isListingBadgeId(badgeId)) return errorResponse(unavailable, 404);
  try {
    const response = await readPublicApi('shared/listing-badges/' + badgeId + '/badge.svg');
    if (!response.ok) return errorResponse(unavailable, response.status);
    return new NextResponse(response.body, {
      headers: { 'Content-Type': 'image/svg+xml; charset=utf-8', 'Cache-Control': 'public, max-age=3600',
        'Content-Security-Policy': "default-src 'none'; style-src 'unsafe-inline'", 'X-Content-Type-Options': 'nosniff' },
    });
  } catch {
    return errorResponse('Unable to draw the badge.', 503);
  }
}
