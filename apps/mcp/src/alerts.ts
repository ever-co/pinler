import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { z } from 'zod';

export function registerAlerts(
  server: ToolRegistry,
  call: (path: string, body?: unknown) => Promise<CallToolResult>,
) {
  const project = { projectId: z.uuid() };
  const read = { readOnlyHint: true };
  const write = { readOnlyHint: false, destructiveHint: false, idempotentHint: true };
  server.registerTool(
    'list_alert_sinks',
    {
      description: 'List alert destinations granted to the project tenant.',
      inputSchema: project,
      annotations: read,
    },
    ({ projectId }) => call('/projects/' + projectId + '/alert-sinks'),
  );
  server.registerTool(
    'list_alert_rules',
    { description: 'List enabled and paused project alert rules.', inputSchema: project, annotations: read },
    ({ projectId }) => call('/projects/' + projectId + '/alert-rules'),
  );
  server.registerTool(
    'list_research_alerts',
    {
      description: 'Read the project inbox, delivery state and evidence run identifiers.',
      inputSchema: {
        ...project,
        limit: z.int().min(1).max(200).default(25),
        offset: z.int().min(0).default(0),
      },
      annotations: read,
    },
    ({ projectId, limit, offset }) =>
      call('/projects/' + projectId + '/alerts?limit=' + limit + '&offset=' + offset),
  );
  server.registerTool(
    'create_alert_rule',
    {
      description:
        'Opt into future observed rank changes, failed research checks, listings that disappear from a destination or '
        + 'replies an agent recorded that wait for the person, drafts an agent or Pinler wrote, '
        + 'mention pages that started or stopped naming the product, '
        + 'or a weekly summary of the submissions whose state changed (submissions-weekly). '
        + 'An external sink receives alert metadata.',
      inputSchema: {
        ...project,
        trigger: z.enum(['run-failed', 'rank-changed', 'listing-removed', 'outreach-needs-you', 'pitch-drafted',
          'mention-live', 'mention-removed', 'submissions-weekly']),
        sinkId: z.string().regex(/^[a-z][a-z0-9-]{0,63}$/),
      },
      annotations: write,
    },
    ({ projectId, ...body }) => call('/projects/' + projectId + '/alert-rules', body),
  );
  server.registerTool(
    'set_alert_rule_state',
    {
      description: 'Enable or pause a project alert rule.',
      inputSchema: { ...project, ruleId: z.uuid(), enabled: z.boolean() },
      annotations: write,
    },
    ({ projectId, ruleId, enabled }) =>
      call('/projects/' + projectId + '/alert-rules/' + ruleId + '/state', { enabled }),
  );
  server.registerTool(
    'mark_research_alert_read',
    {
      description: 'Mark an inbox alert as read for this project.',
      inputSchema: { ...project, alertId: z.uuid() },
      annotations: write,
    },
    ({ projectId, alertId }) => call('/projects/' + projectId + '/alerts/' + alertId + '/read', {}),
  );
  server.registerTool(
    'retry_alert_delivery',
    {
      description: 'Retry a failed or suppressed external delivery with its original event identifier.',
      inputSchema: { ...project, alertId: z.uuid() },
      annotations: write,
    },
    ({ projectId, alertId }) => call('/projects/' + projectId + '/alerts/' + alertId + '/retry', {}),
  );
}
