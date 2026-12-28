import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { z } from 'zod';

type Request = (path: string, body?: unknown, key?: string, method?: 'PUT' | 'PATCH' | 'DELETE') => Promise<CallToolResult>;

const reasons = ['cited', 'leaves-you-out', 'link-gap', 'ranking-list', 'imported'] as const;
// "Leaves you out" follows the reading of a page found for another reason, so the targeting cannot leave it out.
const targetingReasons = ['cited', 'link-gap', 'ranking-list', 'imported'] as const;

export function registerProspects(server: ToolRegistry, request: Request) {
  const project = { projectId: z.uuid() };
  const prospect = { ...project, prospectId: z.uuid() };
  const base = (projectId: string) => '/projects/' + projectId;
  server.registerTool(
    'list_prospects',
    {
      description:
        "List mention prospects: pages and sites worth asking to mention the product, the ones found for the most reasons first. Each one carries why it was found (cited by answers, names competitors but not the product, links to a competitor and not to the product, ranks as a list, imported), its latest reading and its state. Counts give how many are open, shortlisted and skipped.",
      inputSchema: {
        ...project,
        state: z.enum(['open', 'shortlisted', 'skipped']).optional(),
        reason: z.enum(reasons).optional(),
        host: z.string().min(1).max(253).optional(),
        limit: z.int().min(1).max(200).optional(),
        offset: z.int().min(0).max(2147483647).optional(),
      },
      annotations: { readOnlyHint: true, openWorldHint: false },
    },
    ({ projectId, ...query }) => {
      const params = new URLSearchParams();
      for (const [key, value] of Object.entries(query)) {
        if (value !== undefined) params.set(key, String(value));
      }
      return request(base(projectId) + '/prospects?' + params.toString());
    },
  );
  server.registerTool(
    'get_prospect',
    {
      description: 'Read one mention prospect with every reason it was found for and its latest reading.',
      inputSchema: prospect,
      annotations: { readOnlyHint: true, openWorldHint: false },
    },
    ({ projectId, prospectId }) => request(base(projectId) + '/prospects/' + prospectId),
  );
  server.registerTool(
    'refresh_prospects',
    {
      description:
        "Find mention prospects in what the project already holds, at no cost: other sites' pages its answers cited, the referring sites of its link gap runs and the ranked lists of its search result runs. The project's own sites, saved competitors and blocked domains are left out, and prospects already shortlisted or skipped keep their state.",
      inputSchema: project,
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId }) => request(base(projectId) + '/prospects/refresh', {}),
  );
  server.registerTool(
    'import_prospects',
    {
      description:
        'Add up to 200 page addresses or bare sites such as example.com, which stand for the whole site, with an optional note on where they came from. Lines that are not web addresses, blocked sites, the project\'s own sites and saved competitors come back refused with the reason.',
      inputSchema: {
        ...project,
        addresses: z.array(z.string().min(1).max(2048)).min(1).max(200),
        note: z.string().max(300).optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, ...body }) => request(base(projectId) + '/prospects/import', body),
  );
  server.registerTool(
    'check_prospect',
    {
      description:
        "Read a prospect's address from its own site and keep whether it is live, its language, and whether it links or names the product and the saved competitors. Read it before shortlisting: a reading older than 30 days does not count.",
      inputSchema: prospect,
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId, prospectId }) => request(base(projectId) + '/prospects/' + prospectId + '/check', {}),
  );
  server.registerTool(
    'update_prospect',
    {
      description:
        'Shortlist, skip or reopen a prospect. Shortlisting needs a reading from the last 30 days that found the page live, in a targeted language, without a link to the product, and only one address per site can be shortlisted. Skipping needs a short reason the person gave or agreed to.',
      inputSchema: {
        ...prospect,
        state: z.enum(['open', 'shortlisted', 'skipped']),
        skipReason: z.string().min(1).max(300).optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, prospectId, ...body }) =>
      request(base(projectId) + '/prospects/' + prospectId, body, undefined, 'PATCH'),
  );
  server.registerTool(
    'get_outreach_targeting',
    {
      description:
        'Read the outreach targeting: the reasons left out, the languages kept (none means every language) and the blocked domains, with the revision to send when saving.',
      inputSchema: project,
      annotations: { readOnlyHint: true, openWorldHint: false },
    },
    ({ projectId }) => request(base(projectId) + '/outreach/targeting'),
  );
  server.registerTool(
    'save_outreach_targeting',
    {
      description:
        'Save the reasons to leave out and the language codes to keep, such as en or fr. Send the revision get_outreach_targeting returned. The next refresh skips open prospects found only for reasons left out.',
      inputSchema: {
        ...project,
        revision: z.int().min(0),
        skipReasons: z.array(z.enum(targetingReasons)),
        languages: z.array(z.string().regex(/^[a-zA-Z]{2,3}$/)).max(20),
      },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, ...body }) => request(base(projectId) + '/outreach/targeting', body, undefined, 'PUT'),
  );
  server.registerTool(
    'list_blocked_domains',
    {
      description: 'List the sites never to approach. A blocked site covers its subdomains.',
      inputSchema: project,
      annotations: { readOnlyHint: true, openWorldHint: false },
    },
    ({ projectId }) => request(base(projectId) + '/outreach/blocked-domains'),
  );
  server.registerTool(
    'block_domains',
    {
      description:
        'Block sites never to approach, such as example.com. Their open and shortlisted prospects are skipped, and refresh and import leave them out from then on.',
      inputSchema: { ...project, domains: z.array(z.string().min(1).max(253)).min(1).max(500) },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, ...body }) => request(base(projectId) + '/outreach/blocked-domains', body),
  );
  server.registerTool(
    'unblock_domains',
    {
      description: 'Remove sites from the blocked list. Prospects skipped when they were blocked stay skipped.',
      inputSchema: { ...project, domains: z.array(z.string().min(1).max(253)).min(1).max(500) },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, ...body }) => request(base(projectId) + '/outreach/blocked-domains/unblock', body),
  );
}
