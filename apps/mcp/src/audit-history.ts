import { z } from 'zod';
import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';

const page = { limit: z.number().int().min(1).max(50).optional(), offset: z.number().int().min(0).optional() };
function query(values: Record<string, string | number | undefined>) {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(values)) if (value !== undefined) params.set(key, String(value));
  return params.size ? '?' + params : '';
}

export function registerAuditHistory(server: ToolRegistry, read: (path: string) => Promise<CallToolResult>) {
  server.registerTool(
    'list_audit_history',
    {
      description:
        'Read a project’s saved audit timeline, measured scope and page findings. Optional dates are inclusive UTC run dates.',
      inputSchema: { projectId: z.uuid(), from: z.iso.date().optional(), to: z.iso.date().optional(), ...page },
      annotations: { readOnlyHint: true }
    },
    ({ projectId, ...filters }) => read('/projects/' + projectId + '/audit-history' + query(filters))
  );
  server.registerTool(
    'get_audit_campaign',
    {
      description:
        'Read coverage and finding changes across stored audits matching the anchor run’s scope. Dates are inclusive UTC run dates. Use compare_audit_findings on a returned pair for its page evidence.',
      inputSchema: {
        projectId: z.uuid(), anchorRunId: z.uuid(), from: z.iso.date().optional(), to: z.iso.date().optional(), ...page
      },
      annotations: { readOnlyHint: true }
    },
    ({ projectId, ...filters }) => read('/projects/' + projectId + '/audit-campaign' + query(filters))
  );
  server.registerTool(
    'compare_audit_findings',
    {
      description: 'Compare two same-scope archived audits and return per-page findings with run observation indices.',
      inputSchema: { projectId: z.uuid(), baselineId: z.uuid(), currentId: z.uuid(), ...page },
      annotations: { readOnlyHint: true }
    },
    ({ projectId, baselineId, currentId, ...filters }) =>
      read('/projects/' + projectId + '/audit-history/' + baselineId + '/compare/' + currentId + query(filters))
  );
}
