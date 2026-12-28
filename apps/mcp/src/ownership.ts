import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { z } from 'zod';
import type { ToolRegistry } from './integration-tools.js';

type Request = (path: string, body?: unknown) => Promise<CallToolResult>;

export function registerOwnership(server: ToolRegistry, request: Request) {
  const ownership = (id: string) => '/projects/' + id + '/ownership';
  server.registerTool(
    'get_site_ownership',
    {
      description:
        'Read whether the owner of the project\'s site proved it set the site up in this project, and how to prove it: a TXT record on the domain or a meta tag on the home page, both holding the project\'s token. Give the person the record or the tag to add.',
      inputSchema: { projectId: z.uuid() },
      annotations: { readOnlyHint: true },
    },
    ({ projectId }) => request(ownership(projectId)),
  );
  server.registerTool(
    'check_site_ownership',
    {
      description:
        'Look for the TXT record and the meta tag again, once the person says they added one. The answer says whether ownership is proven, by which, or what is missing. A record or tag taken away ends the proof at the next check.',
      inputSchema: { projectId: z.uuid() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId }) => request(ownership(projectId) + '/check', {}),
  );
}
