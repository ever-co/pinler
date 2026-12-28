import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { z } from 'zod';

type Request = (path: string, body?: unknown, key?: string, method?: 'PATCH' | 'DELETE') => Promise<CallToolResult>;
type Settings = { credentialFields: { name: string; secret: boolean }[] };

export const slug = z.string().min(1).max(96).regex(/^[a-z0-9][a-z0-9.-]*$/);
const providerId = slug;
const text = (value: unknown): CallToolResult => ({ content: [{ type: 'text', text: JSON.stringify(value) }] });

// Keys, passwords and sign-ins are entered in the workspace, so they never appear in an agent's context.
export function connectionLink(workspace: string | undefined, id: string) {
  if (!workspace) return null;
  try {
    return new URL('/providers#provider-' + id, workspace).toString();
  } catch {
    return null;
  }
}

export function secretFields(settings: Settings, names: string[]) {
  return names.filter((name) => {
    const field = settings.credentialFields.find((candidate) => candidate.name === name);
    return field === undefined || field.secret;
  });
}

export function registerProviders(
  server: ToolRegistry,
  request: Request,
  read: (path: string) => Promise<unknown>,
  workspace: string | undefined,
) {
  const settingsPath = (id: string) => '/providers/' + id + '/settings';
  server.registerTool(
    'get_provider_settings',
    {
      description:
        'Read whether a provider is enabled and configured, its credential fields and its non-secret values. Secret values are never returned.',
      inputSchema: { providerId },
      annotations: { readOnlyHint: true },
    },
    ({ providerId: id }) => request(settingsPath(id)),
  );
  server.registerTool(
    'connect_provider',
    {
      description:
        'Get the workspace link where the person enters a provider key or signs in to Google. Credentials are never passed through an agent.',
      inputSchema: { providerId },
      annotations: { readOnlyHint: true },
    },
    async ({ providerId: id }) => {
      await read(settingsPath(id));
      const url = connectionLink(workspace, id);
      const next = url ? 'Open this link to connect the provider.' : 'Open Providers in the Pinler workspace to connect it.';
      return text({ providerId: id, url, next });
    },
  );
  server.registerTool(
    'update_provider_settings',
    {
      description:
        'Enable or disable a provider, or set its non-secret values such as the selected reporting property. A null value clears it. Secret fields are refused: use connect_provider.',
      inputSchema: {
        providerId,
        enabled: z.boolean().optional(),
        values: z.record(z.string().min(1).max(96), z.string().min(1).max(16384).nullable()).optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    async ({ providerId: id, enabled, values }) => {
      const names = Object.keys(values ?? {});
      if (names.length) {
        const refused = secretFields((await read(settingsPath(id))) as Settings, names);
        if (refused.length) {
          throw new Error('Enter ' + refused.join(', ') + ' in the workspace. Call connect_provider for the link.');
        }
      }
      const body = { enabled, ...(names.length ? { credentials: values } : {}) };
      return request(settingsPath(id), body, undefined, 'PATCH');
    },
  );
  server.registerTool(
    'disconnect_provider',
    {
      description: 'Disable a provider and delete its stored credentials for this workspace.',
      inputSchema: { providerId },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ providerId: id }) => request(settingsPath(id), undefined, undefined, 'DELETE'),
  );
  server.registerTool(
    'list_reporting_properties',
    {
      description: 'List the Search Console sites or GA4 properties the connected Google account can read.',
      inputSchema: { providerId },
      annotations: { readOnlyHint: true },
    },
    ({ providerId: id }) => request('/providers/' + id + '/properties'),
  );
}
