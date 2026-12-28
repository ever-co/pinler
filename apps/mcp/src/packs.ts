import { z } from 'zod';
import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';

export function registerPacks(server: ToolRegistry, request: (path: string, body?: unknown) => Promise<CallToolResult>) {
  const project = { projectId: z.uuid() };
  const pack = { ...project, packId: z.string().regex(/^[a-z][a-z0-9-]{0,63}$/) };
  const base = (id: string) => '/projects/' + id + '/packs';
  server.registerTool('list_research_packs', { description: 'List industry and locale research packs for a project.',
    inputSchema: project, annotations: { readOnlyHint: true } }, ({ projectId }) => request(base(projectId)));
  server.registerTool('preview_research_pack', { description: 'Inspect exact watch checks and provider readiness.',
    inputSchema: pack, annotations: { readOnlyHint: true } }, ({ projectId, packId }) => request(base(projectId) + '/' + packId));
  server.registerTool('apply_research_pack', { description: 'Save missing checks to the Watchlist. Consumes zero supplier calls.',
    inputSchema: { ...pack, revision: z.number().int().positive() }, annotations: { idempotentHint: true, destructiveHint: false, openWorldHint: false } },
    ({ projectId, packId, revision }) => request(base(projectId) + '/' + packId + '/apply', { revision }));
}
