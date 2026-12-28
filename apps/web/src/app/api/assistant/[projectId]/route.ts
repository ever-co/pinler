import { NextRequest, NextResponse } from 'next/server';
import { errorResponse } from '../../../../lib/api-server';
import { sameOrigin } from '../../../../lib/server-session.mjs';
import { browserCredential } from '../../../../lib/browser-auth';
import { isResearchIntent } from '../../../../lib/chat-types';
import { modelFor, workspaceModel, selectResearch } from '../../../../lib/assistant-model';
import { readProject, researchReply, ResearchReadError } from '../../../../lib/assistant-research';

type Context = { params: Promise<{ projectId: string }> };
function result(data: unknown) {
  return NextResponse.json(data, { headers: { 'cache-control': 'no-store' } });
}
async function serve(request: NextRequest, context: Context) {
  if (request.method === 'POST' && !sameOrigin(request)) return errorResponse('Invalid request origin.', 403);
  const token = browserCredential(request.cookies);
  if (!token) return errorResponse('Reconnect to your workspace.', 401);
  const { projectId } = await context.params;
  if (!/^[\w-]{1,96}$/.test(projectId)) return errorResponse('Unknown project.', 404);
  try {
    const project = await readProject<{ workspaceRef?: string }>(token, projectId);
    const workspaceRef = typeof token !== 'string' && typeof project.workspaceRef === 'string' && /^[a-f0-9]{64}$/.test(project.workspaceRef)
      ? project.workspaceRef : null;
    const model = typeof token === 'string' ? modelFor(token) : workspaceModel(workspaceRef);
    if (request.method === 'GET') return result({ modelConfigured: !!model, ...(workspaceRef && { workspaceRef }) });
    if (Number(request.headers.get('content-length')) > 8192) return errorResponse('The question is too long.', 413);
    const text = await request.text();
    if (text.length > 8192) return errorResponse('The question is too long.', 413);
    let body;
    try {
      body = JSON.parse(text);
    } catch {
      return errorResponse('Enter a research question.', 400);
    }
    if (!body || typeof body !== 'object' || Array.isArray(body)) return errorResponse('Invalid question.', 400);
    let action = body.action;
    let term = body.term ?? '';
    if (action === 'ask') {
      if (!model) return errorResponse('A workspace model is unavailable. Use the research questions below.', 503);
      if (
        body.allowModel !== true ||
        typeof body.question !== 'string' ||
        !body.question.trim() ||
        body.question.length > 800
      )
        return errorResponse('Enter a question and authorize sending it to the workspace model.', 400);
      const previous = body.previous ?? [];
      if (
        !Array.isArray(previous) ||
        previous.length > 3 ||
        !previous.every((x) => typeof x === 'string' && x.length <= 800)
      )
        return errorResponse('Invalid conversation context.', 400);
      try {
        const selection = await selectResearch(model, body.question.trim(), previous);
        action = selection.action;
        term = selection.term;
      } catch {
        return errorResponse(
          'The workspace model could not select a research operation. Use the project questions below.',
          503
        );
      }
    }
    if (
      !isResearchIntent(action) ||
      typeof term !== 'string' ||
      term.length > 160 ||
      (action === 'find' && !term.trim())
    )
      return errorResponse('Choose a supported research operation.', 400);
    return result(await researchReply(token, projectId, action, term.trim()));
  } catch (cause) {
    if (cause instanceof ResearchReadError)
      return errorResponse(
        cause.status === 401
          ? 'Reconnect to your workspace.'
          : cause.status === 404
            ? 'Project unavailable.'
            : 'Project research is unavailable.',
        cause.status
      );
    return errorResponse('The research service could not be reached.', 503);
  }
}
export { serve as GET, serve as POST };
