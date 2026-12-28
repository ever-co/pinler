import express from 'express';
import { registerAgency } from './agency.js';
import { apiRefusal } from './api-refusal.js';
import { registerAuditHistory } from './audit-history.js';
import { registerAlerts } from './alerts.js';
import { registerContent } from './content.js';
import { registerOwnership } from './ownership.js';
import { registerPacks } from './packs.js';
import { registerPlans } from './plans.js';
import { registerMentions } from './mentions.js';
import { registerOutreach } from './outreach.js';
import { registerPitches } from './pitches.js';
import { registerProspects } from './prospects.js';
import { registerProviders } from './providers.js';
import { publicToolRequest, registerPublicTools } from './public-tools.js';
import { registerSavedViews } from './saved-views.js';
import { registerSubmissions } from './submissions.js';
import { registerPressReleases } from './press-releases.js';
import { registerWorkspace } from './workspace.js';
import { oidc } from './oauth.js';
import { toolRegistry, type IntegrationScope } from './integration-tools.js';
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { StreamableHTTPServerTransport } from '@modelcontextprotocol/sdk/server/streamableHttp.js';
import { z } from 'zod';

const api = (process.env.PINLER_API_URL || 'http://127.0.0.1:4310/v1').replace(/\/$/, '');
const app = express();
app.disable('x-powered-by');
app.use(express.json({ limit: '2mb' }));
const oauth = oidc(app);
const uuid = z.uuid();
const selector = { projectId: uuid };
const runSelector = { ...selector, runId: uuid };
const keywordObservation = { ...runSelector, observationIndex: z.number().int().min(0).max(2147483647) };
function rankWatchPath({ projectId, runId, observationIndex }: { projectId: string; runId: string; observationIndex: number }) {
  return '/projects/' + projectId + '/runs/' + runId + '/observations/' + observationIndex + '/rank-watch';
}
const job = {
  ...selector,
  providerId: z.string().min(1),
  capability: z.string().min(1),
  input: z.record(z.string(), z.unknown()),
};

async function callApi(path: string, token: string, body?: unknown, key?: string, method?: 'PUT' | 'PATCH' | 'DELETE') {
  const response = await fetch(api + path, {
    method: method ?? (body === undefined ? 'GET' : 'POST'),
    headers: {
      authorization: token,
      'content-type': 'application/json',
      ...(key ? { 'idempotency-key': key } : {}),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
    redirect: 'error',
    signal: AbortSignal.timeout(15000),
  });
  if (!response.ok) {
    const text = await response.text().catch(() => '');
    throw new Error(apiRefusal(response.status, text));
  }
  return response.json();
}
function makeServer(token: string, scope?: IntegrationScope) {
  const mcp = new McpServer({ name: 'ever-pinler', version: '0.1.0' });
  const server = toolRegistry(mcp, scope);
  const result = async (path: string, body?: unknown, key?: string, method?: 'PUT' | 'PATCH' | 'DELETE') => ({
    content: [{ type: 'text' as const, text: JSON.stringify(await callApi(path, token, body, key, method)) }],
  });
  registerAgency(server, result);
  registerAuditHistory(server, result);
  registerAlerts(server, result);
  registerContent(server, result);
  registerOwnership(server, result);
  registerWorkspace(server, result);
  registerPacks(server, result);
  registerPlans(server, result);
  registerMentions(server, result);
  registerProspects(server, result);
  registerPitches(server, result);
  registerOutreach(server, result);
  registerProviders(server, result, (path) => callApi(path, token), process.env.PINLER_PUBLIC_URL);
  registerSavedViews(server, result);
  registerSubmissions(server, result);
  registerPressReleases(server, result);
  registerPublicTools(server, publicToolRequest(api, token));
  server.registerTool('prepare_keyword_rank_watch', {
    description: 'Read a stored keyword and the compatible rank providers and devices available for its location.',
    inputSchema: keywordObservation, annotations: { readOnlyHint: true, openWorldHint: false },
  }, source => result(rankWatchPath(source)));
  server.registerTool('save_keyword_rank_watch', {
    description: 'Save the chosen rank watch from its original observation. Running or scheduling a check is a separate action.',
    inputSchema: { ...keywordObservation, providerId: z.string().min(1).max(96), device: z.string().min(1).max(80).optional() },
    annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
  }, ({ providerId, device, ...source }) => result(rankWatchPath(source), { providerId, device }));
  server.registerTool(
    'list_projects',
    {
      description: 'List accessible research projects.',
      inputSchema: {},
      annotations: { readOnlyHint: true },
    },
    () => result('/projects'),
  );
  server.registerTool(
    'create_project',
    {
      description: 'Create a research project for a domain. Market defaults to US and language to en.',
      inputSchema: {
        name: z.string().trim().min(1).max(160),
        domain: z.string().trim().min(3).max(253),
        market: z.string().regex(/^[A-Z]{2}$/).optional(),
        language: z.string().regex(/^[a-z]{2,3}(-[A-Z]{2})?$/).optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    (body) => result('/projects', body),
  );
  server.registerTool(
    'get_project',
    {
      description: 'Read one project with its domain, market and language.',
      inputSchema: selector,
      annotations: { readOnlyHint: true },
    },
    ({ projectId }) => result('/projects/' + projectId),
  );
  server.registerTool(
    'list_providers',
    {
      description: 'Discover research operations, inputs and supplier availability.',
      inputSchema: {},
      annotations: { readOnlyHint: true },
    },
    () => result('/providers'),
  );
  server.registerTool(
    'list_runs',
    {
      description: 'List observations collected for a project.',
      inputSchema: selector,
      annotations: { readOnlyHint: true },
    },
    ({ projectId }) => result('/projects/' + projectId + '/runs'),
  );
  server.registerTool(
    'get_run',
    {
      description: 'Inspect run status, observations, citations and recommendations.',
      inputSchema: runSelector,
      annotations: { readOnlyHint: true },
    },
    ({ projectId, runId }) => result('/projects/' + projectId + '/runs/' + runId),
  );
  server.registerTool(
    'estimate_research',
    {
      description: 'Save a project estimate of the planned supplier usage and any known historical cost. Estimating does not contact a supplier.',
      inputSchema: job,
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId, ...body }) => result('/projects/' + projectId + '/estimates', body),
  );
  server.registerTool(
    'run_research',
    {
      description:
        'Queue a research operation. External suppliers can incur usage charges. Reuse a request key for the same action.',
      inputSchema: { ...job, requestKey: z.string().min(1).max(100) },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true },
    },
    ({ projectId, requestKey, ...body }) => result('/projects/' + projectId + '/runs', body, requestKey),
  );
  server.registerTool(
    'create_brief',
    {
      description: 'Save an evidence-linked brief from a completed run.',
      inputSchema: runSelector,
      annotations: { readOnlyHint: false, destructiveHint: false },
    },
    ({ projectId, runId }) => result('/projects/' + projectId + '/briefs', { runId }),
  );
  server.registerTool(
    'list_briefs',
    {
      description: 'Retrieve project briefs for planning and handoff.',
      inputSchema: selector,
      annotations: { readOnlyHint: true },
    },
    ({ projectId }) => result('/projects/' + projectId + '/briefs'),
  );
  server.registerTool(
    'get_dashboard',
    {
      description: 'Read rank, citation and mention coverage for the project window, and the authority of the project site from its latest backlink measurement (the supplier\'s domain rank with its scale, and referring domains).',
      inputSchema: { ...selector, days: z.number().int().min(1).max(365).optional() },
      annotations: { readOnlyHint: true },
    },
    ({ projectId, days }) => result('/projects/' + projectId + '/dashboard?days=' + (days ?? 30)),
  );
  server.registerTool(
    'compare_answer_cohorts',
    {
      description: 'Compare recorded answer mentions and citations in two inclusive UTC date windows. Returns matched prompt and collection contexts, known denominators and evidence.',
      inputSchema: { ...selector, baselineFrom: z.iso.date(), baselineTo: z.iso.date(),
        currentFrom: z.iso.date(), currentTo: z.iso.date(), limit: z.number().int().min(1).max(200).optional(),
        offset: z.number().int().min(0).max(2147483647).optional(), evidenceLimit: z.number().int().min(1).max(20).optional(),
        evidenceOffset: z.number().int().min(0).max(2147483647).optional() },
      annotations: { readOnlyHint: true },
    },
    ({ projectId, baselineFrom, baselineTo, currentFrom, currentTo, limit, offset, evidenceLimit, evidenceOffset }) => {
      const query = new URLSearchParams({ baselineFrom, baselineTo, currentFrom, currentTo });
      if (limit !== undefined) query.set('limit', String(limit));
      if (offset !== undefined) query.set('offset', String(offset));
      if (evidenceLimit !== undefined) query.set('evidenceLimit', String(evidenceLimit));
      if (evidenceOffset !== undefined) query.set('evidenceOffset', String(evidenceOffset));
      return result('/projects/' + projectId + '/answer-cohorts?' + query);
    },
  );
  server.registerTool(
    'list_watchlist',
    {
      description: 'Read saved keywords and buyer questions.',
      inputSchema: selector,
      annotations: { readOnlyHint: true },
    },
    ({ projectId }) => result('/projects/' + projectId + '/watchlist'),
  );
  server.registerTool(
    'list_actions',
    {
      description: 'Read prioritized evidence-based recommendations and their status.',
      inputSchema: selector,
      annotations: { readOnlyHint: true },
    },
    ({ projectId }) => result('/projects/' + projectId + '/actions'),
  );
  server.registerTool(
    'compare_runs',
    {
      description: 'Compare two completed samples of the same research series.',
      inputSchema: { ...runSelector, baselineId: uuid },
      annotations: { readOnlyHint: true },
    },
    ({ projectId, runId, baselineId }) =>
      result('/projects/' + projectId + '/runs/' + runId + '/compare/' + baselineId),
  );
  server.registerTool(
    'get_usage',
    {
      description: 'Read metered research run allowances and reservations.',
      inputSchema: {},
      annotations: { readOnlyHint: true },
    },
    () => result('/usage'),
  );
  const page = { limit: z.int().min(1).max(200).optional(), offset: z.int().min(0).max(2147483647).optional() };
  server.registerTool('list_estimates', {
    description: 'Read saved cost estimates for the project, newest first.',
    inputSchema: { ...selector, ...page }, annotations: { readOnlyHint: true },
  }, ({ projectId, limit = 50, offset = 0 }) => result('/projects/' + projectId + '/estimates?limit=' + limit + '&offset=' + offset));
  server.registerTool('list_agency_reports', {
    description: 'List agency reports managed by an authorized project.',
    inputSchema: { ...selector, ...page }, annotations: { readOnlyHint: true },
  }, ({ projectId, limit = 50, offset = 0 }) => result('/projects/' + projectId + '/agency-reports?limit=' + limit + '&offset=' + offset));
  server.registerTool('get_agency_coverage', {
    description: 'Read approved aggregate citation counts and source labels from an agency report.',
    inputSchema: { ...selector, reportId: uuid, ...page }, annotations: { readOnlyHint: true },
  }, ({ projectId, reportId, limit = 50, offset = 0 }) => result('/projects/' + projectId + '/agency-reports/' + reportId +
    '/summary?limit=' + limit + '&offset=' + offset));
  server.registerTool('list_reports', {
    description: 'Discover installed read-only project reports and their versioned evidence capabilities.',
    inputSchema: { ...selector, ...page }, annotations: { readOnlyHint: true },
  }, ({ projectId, limit = 50, offset = 0 }) => result('/projects/' + projectId + '/reports?limit=' + limit + '&offset=' + offset));
  server.registerTool('get_report', {
    description: 'Read paginated observed topics and links to the exact stored evidence. Use a group key for more evidence.',
    inputSchema: { ...selector, ...page, reportId: z.string().regex(/^[a-z][a-z0-9-]{1,63}$/),
      group: z.string().regex(/^[a-f0-9]{64}$/).optional(), evidenceLimit: z.int().min(1).max(20).optional(),
      evidenceOffset: z.int().min(0).max(2147483647).optional() }, annotations: { readOnlyHint: true },
  }, ({ projectId, reportId, ...options }) => {
    const query = new URLSearchParams(Object.entries(options).map(([key, value]) => [key, String(value)]));
    return result('/projects/' + projectId + '/reports/' + reportId + '?' + query);
  });
  return mcp;
}
app.get('/health', (_req, res) => res.json({ status: 'ok' }));
app.post('/mcp', async (req, res) => {
  // Browsers using the integration must explicitly be trusted by its operator.
  const origin = req.header('origin'),
    allowed = (process.env.PINLER_MCP_ORIGINS ?? '').split(',').map((x) => x.trim());
  if (origin && !allowed.includes(origin)) {
    res.sendStatus(403);
    return;
  }
  let token = req.header('authorization');
  const unauthorized = () => {
    res.set('WWW-Authenticate', oauth?.challenge ?? 'Bearer');
    res.sendStatus(401);
  };
  if (!token?.startsWith('Bearer ')) {
    unauthorized();
    return;
  }
  if (oauth && token.slice(7).split('.').length === 3) {
    try {
      token = await oauth.resolve(token.slice(7));
    } catch {
      unauthorized();
      return;
    }
  }
  let scope: IntegrationScope | undefined;
  try {
    const auth = await fetch(api + '/providers', {
      headers: { authorization: token },
      redirect: 'error',
      signal: AbortSignal.timeout(5000),
    });
    await auth.body?.cancel();
    const grant = auth.headers.get('x-pinler-integration-scope');
    if (grant !== null && grant !== 'read' && grant !== 'research') throw new Error('Unexpected integration scope.');
    scope = grant ?? undefined;
    if (!auth.ok) {
      if (auth.status === 401) unauthorized();
      else res.sendStatus(auth.status === 403 ? 403 : 502);
      return;
    }
  } catch {
    res.sendStatus(502);
    return;
  }
  const server = makeServer(token, scope);
  const transport = new StreamableHTTPServerTransport({
    sessionIdGenerator: undefined,
    enableJsonResponse: true,
  });
  res.on('close', () => {
    void server.close();
  });
  try {
    await server.connect(transport);
    await transport.handleRequest(req, res, req.body);
  } catch {
    if (!res.headersSent) res.sendStatus(500);
  }
});
app.all('/mcp', (_req, res) => {
  res.set('Allow', 'POST');
  res.sendStatus(405);
});
const port = Number(process.env.PINLER_MCP_PORT || 4312);
app.listen(port, process.env.PINLER_MCP_HOST || '127.0.0.1', () =>
  console.info('Ever Pinler MCP listening on port ' + port),
);
