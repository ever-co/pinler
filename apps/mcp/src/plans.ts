import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { z } from 'zod';
import { slug } from './providers.js';

type Request = (path: string, body?: unknown, key?: string, method?: 'PATCH') => Promise<CallToolResult>;

export function registerPlans(server: ToolRegistry, request: Request) {
  const project = { projectId: z.uuid() };
  const page = { limit: z.int().min(1).max(200).optional(), offset: z.int().min(0).max(2147483647).optional() };
  const interval = z.int().min(15).max(525600);
  const job = {
    providerId: slug,
    capability: slug,
    input: z.record(z.string(), z.unknown()),
  };
  const base = (projectId: string) => '/projects/' + projectId;
  server.registerTool(
    'create_schedule',
    {
      description:
        'Repeat a research operation every intervalMinutes (15 to 525600). Each scheduled run uses the provider like run_research and can incur usage charges.',
      inputSchema: { ...project, ...job, intervalMinutes: interval },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId, ...body }) => request(base(projectId) + '/schedules', body),
  );
  server.registerTool(
    'list_schedules',
    {
      description: 'List recurring measurements, newest first, with their interval, next run and enabled state.',
      inputSchema: { ...project, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId, limit = 50, offset = 0 }) =>
      request(base(projectId) + '/schedules?limit=' + limit + '&offset=' + offset),
  );
  server.registerTool(
    'update_schedule',
    {
      description: 'Pause or resume a recurring measurement.',
      inputSchema: { ...project, scheduleId: z.uuid(), enabled: z.boolean() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, scheduleId, enabled }) =>
      request(base(projectId) + '/schedules/' + scheduleId, { enabled }, undefined, 'PATCH'),
  );
  server.registerTool(
    'save_watch',
    {
      description: 'Save a keyword, buyer question, page, domain or custom check to the Watchlist so it can be run or scheduled again.',
      inputSchema: {
        ...project,
        ...job,
        name: z.string().trim().min(1).max(160),
        kind: z.enum(['keyword', 'prompt', 'page', 'domain', 'custom']),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId, ...body }) => request(base(projectId) + '/watchlist', body),
  );
  server.registerTool(
    'run_watch',
    {
      description:
        'Queue a saved Watchlist check now. External suppliers can incur usage charges. Reuse a request key for the same action.',
      inputSchema: { ...project, itemId: z.uuid(), requestKey: z.string().regex(/^[A-Za-z0-9_:.-]{1,160}$/) },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true },
    },
    ({ projectId, itemId, requestKey }) => request(base(projectId) + '/watchlist/' + itemId + '/runs', {}, requestKey),
  );
  server.registerTool(
    'schedule_watch',
    {
      description:
        'Repeat a saved Watchlist check every intervalMinutes (15 to 525600). Each scheduled run can incur usage charges.',
      inputSchema: { ...project, itemId: z.uuid(), intervalMinutes: interval },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId, itemId, intervalMinutes }) =>
      request(base(projectId) + '/watchlist/' + itemId + '/schedules', { intervalMinutes }),
  );
  server.registerTool(
    'update_action',
    {
      description:
        'Record a decision on a recommended action: status, priority, owner or external reference. Marking it verified needs a later completed run with the same measurement settings, given as verificationRunId. A null value clears owner, externalRef or verificationRunId.',
      inputSchema: {
        ...project,
        actionId: z.uuid(),
        status: z.enum(['open', 'in_progress', 'implemented', 'verified', 'dismissed']).optional(),
        priority: z.enum(['high', 'medium', 'low']).optional(),
        owner: z.string().min(1).max(160).nullable().optional(),
        externalRef: z.string().min(1).max(1024).nullable().optional(),
        verificationRunId: z.uuid().nullable().optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, actionId, ...patch }) =>
      request(base(projectId) + '/actions/' + actionId, patch, undefined, 'PATCH'),
  );
}
