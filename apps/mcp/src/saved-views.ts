import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { z } from 'zod';
type Request = (path: string, body?: unknown, key?: string, method?: 'PATCH') => Promise<CallToolResult>;
const target = z.enum(['answer-cohorts', 'audit-history']);
const filters = z.record(z.string(), z.union([z.string(), z.number().int()]));
const title = z.string().trim().min(1).max(120);
export function registerSavedViews(server: ToolRegistry, request: Request) {
  server.registerTool(
    'list_saved_views',
    {
      description: 'List named active or archived reports in this authorized project.',
      inputSchema: {
        projectId: z.uuid(),
        state: z.enum(['active', 'archived']).optional(),
        limit: z.number().int().min(1).max(200).optional(),
        offset: z.number().int().min(0).optional()
      },
      annotations: { readOnlyHint: true }
    },
    ({ projectId, ...options }) => {
      const params = new URLSearchParams();
      for (const [key, value] of Object.entries(options)) if (value !== undefined) params.set(key, String(value));
      return request('/projects/' + projectId + '/saved-views?' + params.toString());
    }
  );
  server.registerTool(
    'get_saved_view',
    {
      description: 'Read a saved report target, explicit filters, audit selections and current revision.',
      inputSchema: { projectId: z.uuid(), viewId: z.uuid() },
      annotations: { readOnlyHint: true }
    },
    ({ projectId, viewId }) => request('/projects/' + projectId + '/saved-views/' + viewId)
  );
  server.registerTool(
    'create_saved_view',
    {
      description:
        'Save named answer comparison windows or audit history filters for a project. Reuse the request key when retrying.',
      inputSchema: {
        projectId: z.uuid(),
        name: title,
        report: target,
        filters,
        requestKey: z.string().min(1).max(100)
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true }
    },
    ({ projectId, requestKey, ...body }) => request('/projects/' + projectId + '/saved-views', body, requestKey)
  );
  server.registerTool(
    'update_saved_view',
    {
      description: 'Rename or change a saved report, or explicitly archive or restore it, using its current revision.',
      inputSchema: {
        projectId: z.uuid(),
        viewId: z.uuid(),
        revision: z.number().int().min(1),
        name: title.optional(),
        report: target.optional(),
        filters: filters.optional(),
        archived: z.boolean().optional()
      },
      annotations: { readOnlyHint: false, destructiveHint: false }
    },
    ({ projectId, viewId, ...body }) =>
      request('/projects/' + projectId + '/saved-views/' + viewId, body, undefined, 'PATCH')
  );
}
