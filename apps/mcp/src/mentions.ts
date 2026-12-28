import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { z } from 'zod';
import { slug } from './providers.js';

type Request = (path: string, body?: unknown, key?: string, method?: 'PUT' | 'PATCH' | 'DELETE') => Promise<CallToolResult>;

export function registerMentions(server: ToolRegistry, request: Request) {
  const project = { projectId: z.uuid() };
  const base = (projectId: string) => '/projects/' + projectId;
  server.registerTool(
    'get_buyer_questions',
    {
      description:
        'Read the buyer questions: what a buyer would ask an answer engine without naming the product, the competitors the answers are read against, and the answer routes that already ask each question on a schedule.',
      inputSchema: project,
      annotations: { readOnlyHint: true, openWorldHint: false },
    },
    ({ projectId }) => request(base(projectId) + '/buyer-questions'),
  );
  server.registerTool(
    'save_buyer_questions',
    {
      description:
        'Save the whole list of buyer questions (up to 50, 300 characters each) and competitors (up to 10 sites such as acme.com). Write questions as a buyer would ask them, without the product name. Send the revision get_buyer_questions returned, 0 before the first save. Removing a question pauses the schedules that ask it; paused says how many.',
      inputSchema: {
        ...project,
        revision: z.int().min(0),
        questions: z.array(z.string().min(1).max(300)).max(50),
        competitors: z.array(z.string().min(1).max(253)).max(10),
      },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, ...body }) => request(base(projectId) + '/buyer-questions', body, undefined, 'PUT'),
  );
  server.registerTool(
    'suggest_buyer_questions',
    {
      description:
        "Suggest buyer questions from the project's keyword research, the product profile's categories and the saved competitors. Nothing is saved: keep the ones worth asking with save_buyer_questions, or write better ones yourself.",
      inputSchema: { ...project, limit: z.int().min(1).max(50).optional() },
      annotations: { readOnlyHint: true, openWorldHint: false },
    },
    ({ projectId, ...body }) => request(base(projectId) + '/buyer-questions/suggestions', body),
  );
  server.registerTool(
    'track_buyer_questions',
    {
      description:
        "Ask every saved buyer question on one answer route every intervalMinutes. Without confirm it schedules nothing and returns the number of new schedules, the runs they make every 30 days and the estimate for one run, which joins the project's estimates: show that to the person before confirming, since every scheduled run can cost money. To confirm, pass the revision from the preview; if the questions were saved again since, the confirm is refused and you preview again. Options carry the route's other fields, such as engine or model, never prompt, brand or comparisonDomains.",
      inputSchema: {
        ...project,
        providerId: slug,
        options: z.record(z.string(), z.unknown()).optional(),
        intervalMinutes: z.int().min(15).max(525600),
        confirm: z.boolean().optional(),
        revision: z.int().min(0).optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, ...body }) => request(base(projectId) + '/buyer-questions/track', body),
  );
  server.registerTool(
    'list_cited_pages',
    {
      description:
        "List the pages the project's captured answers cited in the last days (default 90), the pages cited for the most questions first, with the questions, engines, whether the page is the project's, a competitor's or another site's, and its latest reading.",
      inputSchema: {
        ...project,
        days: z.int().min(1).max(365).optional(),
        owner: z.enum(['project', 'competitor', 'other']).optional(),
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
      return request(base(projectId) + '/cited-pages?' + params.toString());
    },
  );
  server.registerTool(
    'check_cited_page',
    {
      description:
        'Read one cited page from its own site and keep whether it links or names the product and which saved competitors it links or names.',
      inputSchema: { ...project, pageId: z.string().regex(/^[0-9a-f]{64}$/) },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId, pageId }) => request(base(projectId) + '/cited-pages/' + pageId + '/check', {}),
  );
}
