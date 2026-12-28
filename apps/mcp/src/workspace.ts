import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import type { ToolRegistry } from './integration-tools.js';

type Request = (path: string, body?: unknown) => Promise<CallToolResult>;

export function registerWorkspace(server: ToolRegistry, request: Request) {
  server.registerTool(
    'list_workspace_members',
    {
      description:
        'List the people who work in this workspace and their roles. Viewers only read, editors change everything but the member list, owners also invite and remove people. Invitations are made by an owner in the workspace, never by an agent.',
      inputSchema: {},
      annotations: { readOnlyHint: true },
    },
    () => request('/workspace/members'),
  );
}
