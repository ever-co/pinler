import { createServer } from 'node:http';

const key = process.env.PINLER_TEST_KEY;
if (!key) throw new Error('PINLER_TEST_KEY is required for the isolated test server.');
const projects = [],
  runs = [],
  briefs = [],
  schedules = [],
  watchlist = [],
  actions = [];
const external = {
  id: 'search-console',
  name: 'Google search performance',
  capabilities: ['performance'],
  enabled: true,
  configured: false
};
const settings = {
  providerId: external.id,
  enabled: true,
  configured: false,
  configuredAt: null,
  credentialFields: [
    { name: 'accessToken', label: 'Access token', secret: true },
    { name: 'siteUrl', label: 'Site property', secret: false }
  ],
  storedKeys: [],
  values: {},
  storageAvailable: true,
  oauthAvailable: true
};
let pendingState = '';
const reportLine = {
  destinationKind: 'curated-list',
  method: 'github-pull-request',
  preparedAt: '2026-12-01T09:00:00.000Z',
  lastCheckedAt: null,
  link: null,
  indexable: null
};
const sharedReportToken = 'pssr_' + 'a'.repeat(43);
const listingBadge = 'plb_' + 'b'.repeat(22);
const badgeImage = '<svg xmlns="http://www.w3.org/2000/svg" width="127" height="20" role="img" aria-label="Listed on 1 site"><title>Listed on 1 site</title></svg>';
const submissionReport = [
  {
    ...reportLine,
    submissionId: 'submission-listed',
    destinationId: 'awesome-example',
    destination: 'Awesome Example',
    state: 'listed',
    route: 'agent',
    address: 'https://github.com/example-org/awesome-example/pull/7',
    sentAt: '2026-12-02T09:00:00.000Z',
    stateSince: '2026-12-04T09:00:00.000Z',
    lastCheckedAt: '2026-12-07T09:00:00.000Z',
    link: { found: true, href: 'https://pg-bridge.example.com', rel: ['nofollow'], followed: false },
    indexable: true
  },
  {
    ...reportLine,
    submissionId: 'submission-draft',
    destinationId: 'tools-directory',
    destination: 'Tools Directory',
    destinationKind: 'directory',
    method: 'web-form',
    state: 'draft',
    route: null,
    address: null,
    sentAt: null,
    stateSince: '2026-12-01T09:00:00.000Z'
  }
];
const productSite = {
  site: 'pg-bridge.example.com',
  firstSentAt: '2026-12-02T09:00:00.000Z',
  before: { referringDomains: { value: 12, readAt: '2026-11-28', runId: 'run-before' }, monthlyVisits: null },
  latest: { referringDomains: { value: 30, readAt: '2026-12-06', runId: 'run-latest' }, monthlyVisits: null }
};
const submissionSummary = { prepared: 1, sending: 0, needsYou: 0, sent: 0, accepted: 0, listed: 1, closed: 0, open: 2,
  ownSite: productSite };
const provider = {
  id: 'audit',
  name: 'Audit test provider',
  capabilities: ['audit'],
  configured: true,
  operations: {
    audit: {
      description: 'Inspect a page.',
      fields: [{ name: 'url', label: 'Page URL', type: 'text', required: true }]
    }
  }
};
createServer(async (req, res) => {
  let status = 200,
    value;
  const url = new URL(req.url, 'http://127.0.0.1');
  if (url.pathname === '/ready') value = { ok: true };
  else if (url.pathname === '/api/chat' && req.method === 'POST') {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const raw = Buffer.concat(chunks).toString();
    const input = JSON.parse(raw);
    if (req.headers.authorization || req.headers.cookie || raw.includes(key) || input.model !== 'fixture-router') {
      status = 403;
      value = { error: 'Unexpected model credentials' };
    } else
      value = {
        message: {
          role: 'assistant',
          content: JSON.stringify({
            action: { 'invalid response': 'publish', 'Start a new audit': 'newResearch' }[input.messages.at(-1)?.content] ?? 'runs',
            term: ''
          })
        }
      };
  } else if (url.pathname.startsWith('/v1/shared/submission-reports/')) {
    if (req.headers.authorization === 'Bearer ' + sharedReportToken) {
      value = { product: { name: 'Pg Bridge', kind: 'mcp-server', summary: 'Query PostgreSQL from any MCP client.' },
        expiresAt: '2026-12-15T09:00:00.000Z', entries: submissionReport, ownSite: productSite };
    } else {
      status = 404;
      value = { message: 'Shared report is unavailable.' };
    }
  } else if (url.pathname === '/v1/shared/listing-badges/' + listingBadge + '/badge.svg') {
    res.writeHead(200, { 'content-type': 'image/svg+xml' });
    res.end(badgeImage);
    return;
  } else if (url.pathname === '/v1/shared/listing-badges/' + listingBadge) {
    value = { product: { name: 'Pg Bridge', kind: 'mcp-server', summary: 'Query PostgreSQL from any MCP client.' }, listed: 1,
      entries: [{ destination: 'Awesome Example', destinationKind: 'curated-list',
        address: 'https://github.com/example-org/awesome-example/pull/7', listedSince: '2026-12-04T09:00:00.000Z',
        lastCheckedAt: '2026-12-07T09:00:00.000Z' }] };
  } else if (url.pathname.startsWith('/v1/shared/listing-badges/')) {
    status = 404;
    value = { message: 'Listing badge is unavailable.' };
  } else if (req.headers.authorization !== 'Bearer ' + key) {
    status = 401;
    value = { message: 'Unauthorized' };
  } else {
    const path = url.pathname.replace('/v1/', '').split('/');
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const input = chunks.length ? JSON.parse(Buffer.concat(chunks).toString()) : {};
    if (path[0] === 'projects' && path.length === 2 && req.method === 'GET') {
      value = projects.find((p) => p.id === path[1]);
      if (!value) {
        status = 404;
        value = { message: 'Unknown project' };
      }
    } else if (path[0] === 'providers' && path.length === 1)
      value = [
        provider,
        { ...external, enabled: settings.enabled, configured: settings.configured && settings.enabled }
      ];
    else if (path[0] === 'usage') value = { month: '2026-11', meteredRuns: 0, limit: null, remaining: null };
    else if (path[0] === 'providers' && path[1] === external.id) {
      if (path[2] === 'settings') {
        if (req.method === 'PATCH') {
          if (typeof input.enabled === 'boolean') settings.enabled = input.enabled;
          if (input.credentials?.accessToken) {
            settings.storedKeys = ['accessToken'];
            settings.configured = true;
          }
          if (input.credentials?.siteUrl) settings.values = { siteUrl: input.credentials.siteUrl };
          settings.configuredAt = new Date().toISOString();
        } else if (req.method === 'DELETE') {
          settings.storedKeys = [];
          settings.enabled = false;
          settings.configured = false;
          settings.values = {};
        }
        value = settings;
      } else if (path[2] === 'properties') value = [{ id: 'https://example.org/', label: 'Example site' }];
      else if (path[2] === 'oauth' && path[3] === 'start') {
        pendingState = 'search-console.' + crypto.randomUUID();
        value = {
          authorizationUrl: 'https://accounts.google.com/o/oauth2/v2/auth?state=' + pendingState,
          expiresAt: new Date(Date.now() + 600000).toISOString()
        };
      } else if (
        path[2] === 'oauth' &&
        path[3] === 'complete' &&
        input.code === 'fixture-code' &&
        input.state === pendingState
      ) {
        pendingState = '';
        settings.storedKeys = ['accessToken'];
        settings.configured = true;
        settings.enabled = true;
        value = { configured: true };
      } else {
        status = 400;
        value = { message: 'Unknown connection operation' };
      }
    } else if (path.length === 1 && path[0] === 'projects') {
      if (req.method === 'GET') value = projects;
      else {
        value = { ...input, id: 'test-project', createdAt: new Date().toISOString() };
        projects.push(value);
      }
    } else if (path[2] === 'dashboard') {
      value = {
        runCounts: { queued: 0, running: 0, completed: runs.length, failed: 0 },
        answerCoverage: [],
        organicRanks: [],
        citationSources: [],
        recommendationCounts: { open: actions.filter((a) => a.status === 'open').length },
        authority: null
      };
    } else if (path[2] === 'actions') {
      if (req.method === 'PATCH') {
        value = actions.find((a) => a.id === path[3]);
        Object.assign(value, input);
      } else value = actions;
    } else if (path[2] === 'watchlist' && path.length === 3) {
      if (req.method === 'POST') {
        value = { ...input, id: 'watch-item', projectId: path[1], createdAt: new Date().toISOString() };
        watchlist.push(value);
      } else value = watchlist;
    } else if (path[2] === 'runs') {
      if (req.method === 'POST') {
        value = {
          ...input,
          id: 'test-run',
          projectId: path[1],
          series: 'settings',
          createdAt: new Date().toISOString(),
          status: 'completed',
          completedAt: new Date().toISOString(),
          error: null,
          cost: null,
          observations: [{ kind: 'page', label: 'Title', value: 'Research', url: input.input.url }],
          recommendations: [{ title: 'Review title', reason: 'Inspect the observed title.', evidence: [0] }]
        };
        runs.push(value);
        actions.push({
          id: 'action-1',
          runId: value.id,
          projectId: path[1],
          ordinal: 0,
          title: 'Review title',
          reason: 'Inspect the observed title.',
          evidence: [0],
          priority: 'medium',
          status: 'open',
          owner: null,
          verificationRunId: null,
          externalRef: null
        });
      } else value = path[3] ? runs.find((r) => r.id === path[3]) : runs;
    } else if (path[2] === 'briefs') {
      if (req.method === 'POST') {
        const source = runs.find((r) => r.id === input.runId);
        value = {
          id: 'test-brief',
          title: 'Site review',
          projectId: path[1],
          createdAt: source.createdAt,
          runId: source.id,
          observations: source.observations,
          recommendations: source.recommendations
        };
        briefs.push(value);
      } else value = briefs;
    } else if (path[2] === 'schedules') {
      if (req.method === 'POST') {
        value = {
          id: 'test-schedule',
          projectId: path[1],
          createdAt: new Date().toISOString(),
          nextRunAt: new Date().toISOString(),
          enabled: true,
          ...input
        };
        schedules.push(value);
      } else if (req.method === 'PATCH') {
        value = schedules[0];
        value.enabled = input.enabled;
      } else value = schedules;
    } else if (path[2] === 'profile') {
      value = { projectId: path[1], name: 'Pg Bridge', kind: 'mcp-server', summary: 'Query PostgreSQL from any MCP client.' };
    } else if (path[2] === 'submissions' && path[3] === 'report') {
      value = submissionReport;
    } else if (path[2] === 'submissions' && path[3] === 'summary') {
      value = submissionSummary;
    } else {
      status = 404;
      value = { message: 'Unknown test route' };
    }
  }
  res.writeHead(status, { 'content-type': 'application/json' });
  res.end(JSON.stringify(value));
}).listen(14310, '127.0.0.1');
