import type { NextRequest } from 'next/server';
import { forwardAuth } from '../../../../lib/browser-auth';
import { errorResponse } from '../../../../lib/api-server';

async function handle(request: NextRequest, context: { params: Promise<{ path: string[] }> }) {
  const { path } = await context.params;
  if (path.length > 2 || !path.every(part => /^[a-zA-Z0-9_-]{1,256}$/.test(part)))
    return errorResponse('Unknown sign-in request.', 404);
  return forwardAuth(request, path.join('/'));
}
export { handle as GET, handle as POST };
