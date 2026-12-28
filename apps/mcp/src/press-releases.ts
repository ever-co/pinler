import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { z } from 'zod';
import type { ToolRegistry } from './integration-tools.js';

type Request = (path: string, body?: unknown, key?: string, method?: 'PUT' | 'PATCH' | 'DELETE') => Promise<CallToolResult>;

const kind = z.enum(['launch', 'version', 'milestone', 'partnership', 'funding', 'event', 'other']);
const quote = z.strictObject({
  text: z.string().min(1).max(600),
  speaker: z.string().max(120).optional(),
  role: z.string().max(160).optional().describe("The speaker's role and organization."),
  confirmed: z.boolean().optional()
    .describe('True only when the person told you the speaker agreed to be quoted with exactly these words.'),
});
const writes = { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false };
const reads = { readOnlyHint: true, openWorldHint: false };

function query(params: Record<string, string | number | undefined>) {
  const search = new URLSearchParams();
  for (const [name, value] of Object.entries(params)) {
    if (value !== undefined) search.set(name, String(value));
  }
  if (!search.size) return '';
  return '?' + search;
}

export function registerPressReleases(server: ToolRegistry, request: Request) {
  const project = { projectId: z.uuid() };
  const release = { ...project, releaseId: z.uuid() };
  const base = (projectId: string) => '/projects/' + projectId + '/press-releases';
  const one = (projectId: string, releaseId: string) => base(projectId) + '/' + releaseId;
  server.registerTool(
    'list_press_releases',
    {
      description: "List the product's press releases, the latest changed first, with their text, checks and state.",
      inputSchema: {
        ...project,
        state: z.enum(['draft', 'approved', 'archived']).optional(),
        limit: z.number().int().min(1).max(200).optional(),
        offset: z.number().int().min(0).optional(),
      },
      annotations: reads,
    },
    ({ projectId, state, limit, offset }) => request(base(projectId) + query({ state, limit, offset })),
  );
  server.registerTool(
    'create_press_release',
    {
      description:
        'Start a press release draft for one announcement. The closing paragraph comes from the product profile and the contact name '
        + 'from the outreach sender, when they exist. Ask the person for the facts before writing: what happened, when, where, '
        + 'the figures and who may be quoted. Then fill it in with update_press_release.',
      inputSchema: { ...project, kind, headline: z.string().min(1).max(200).optional() },
      annotations: { ...writes, idempotentHint: false },
    },
    ({ projectId, ...body }) => request(base(projectId), body),
  );
  server.registerTool(
    'get_press_release',
    {
      description:
        'Read one press release with its checks. A blocking check holds the approval; a warning is advice. Pass revision to '
        + 'update_press_release and contentHash to approve_press_release.',
      inputSchema: release,
      annotations: reads,
    },
    ({ projectId, releaseId }) => request(one(projectId, releaseId)),
  );
  server.registerTool(
    'update_press_release',
    {
      description:
        'Change a press release. Fields you leave out stay as they are; quotes and evidence are replaced whole. Use only facts, '
        + 'figures and quotes the person gave you, and never make up a quote. Any change drops the approval.',
      inputSchema: {
        ...release,
        revision: z.number().int().min(1).describe('The revision you read.'),
        kind: kind.optional(),
        headline: z.string().max(200).optional().describe('120 characters or fewer, or the approval is refused.'),
        subheading: z.string().min(1).max(300).nullable().optional(),
        city: z.string().max(120).optional(),
        releaseDate: z.iso.date().nullable().optional().describe('The day on the date line, as YYYY-MM-DD.'),
        body: z.string().max(12000).optional()
          .describe('The announcement, 200 to 800 words. A blank line starts a new paragraph. Put quotes in quotes.'),
        quotes: z.array(quote).max(5).optional(),
        evidence: z.array(z.url({ protocol: /^https?$/ }).max(2048)).max(10).optional()
          .describe('Pages that back the announcement. Funding and partnerships need one. They stay out of the text.'),
        about: z.string().max(2000).optional().describe('The closing paragraph about the product or company.'),
        contactName: z.string().max(120).optional(),
        contactEmail: z.email().nullable().optional(),
      },
      annotations: { ...writes, idempotentHint: false },
    },
    ({ projectId, releaseId, ...body }) => request(one(projectId, releaseId), body, undefined, 'PATCH'),
  );
  server.registerTool(
    'approve_press_release',
    {
      description:
        'Approve the exact release the person read, by its contentHash. Show them the whole text first and approve only after '
        + 'they agree. Refused while a blocking check remains. Approving sends nothing.',
      inputSchema: { ...release, contentHash: z.string().regex(/^[a-f0-9]{64}$/) },
      annotations: writes,
    },
    ({ projectId, releaseId, contentHash }) => request(one(projectId, releaseId) + '/approve', { contentHash }),
  );
  server.registerTool(
    'archive_press_release',
    {
      description: 'Put a press release away without deleting it. restore_press_release brings it back.',
      inputSchema: release,
      annotations: writes,
    },
    ({ projectId, releaseId }) => request(one(projectId, releaseId) + '/archive', {}),
  );
  server.registerTool(
    'restore_press_release',
    {
      description: 'Bring an archived press release back as it was, with its approval when the text still is the approved one.',
      inputSchema: release,
      annotations: writes,
    },
    ({ projectId, releaseId }) => request(one(projectId, releaseId) + '/restore', {}),
  );
  server.registerTool(
    'export_press_release',
    {
      description:
        'Get the whole press release as Markdown, HTML or plain text to paste elsewhere. approved says whether this text is the '
        + 'approved one: give an outlet only an approved release.',
      inputSchema: { ...release, format: z.enum(['markdown', 'html', 'text']).optional().describe('Defaults to markdown.') },
      annotations: reads,
    },
    ({ projectId, releaseId, format }) => request(one(projectId, releaseId) + '/export' + query({ format })),
  );
}
