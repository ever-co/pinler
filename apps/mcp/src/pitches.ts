import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { z } from 'zod';

type Request = (path: string, body?: unknown, key?: string, method?: 'PUT' | 'PATCH' | 'DELETE') => Promise<CallToolResult>;

const kinds = ['link-mention', 'add-to-list', 'update-cited-page', 'suggest-resource'] as const;
const contentHash = z.string().regex(/^[a-f0-9]{64}$/);

export function registerPitches(server: ToolRegistry, request: Request) {
  const project = { projectId: z.uuid() };
  const prospect = { ...project, prospectId: z.uuid() };
  const pitch = { ...project, pitchId: z.uuid() };
  const base = (projectId: string) => '/projects/' + projectId;
  const pitchPath = (projectId: string, pitchId: string) => base(projectId) + '/pitches/' + pitchId;
  server.registerTool(
    'list_prospect_contacts',
    {
      description:
        "List the ways to reach whoever runs a prospect's page, as the page and its site's contact page showed them when last read: addresses from mailto links and the page text, the author's name and page, and the contact page. Role addresses such as editor@ are marked. State null means they were never read.",
      inputSchema: prospect,
      annotations: { readOnlyHint: true, openWorldHint: false },
    },
    ({ projectId, prospectId }) => request(base(projectId) + '/prospects/' + prospectId + '/contacts'),
  );
  server.registerTool(
    'refresh_prospect_contacts',
    {
      description:
        "Read a prospect's page and, when it links one, its site's contact page, both on that site only, and keep the contact points they show. Nothing is guessed or verified.",
      inputSchema: prospect,
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId, prospectId }) => request(base(projectId) + '/prospects/' + prospectId + '/contacts/refresh', {}),
  );
  server.registerTool(
    'get_outreach_sender',
    {
      description:
        'Read who pitches are from: the name, company, postal address and opt-out line that make the footer of every pitch, and the opt-out line Pinler suggests.',
      inputSchema: project,
      annotations: { readOnlyHint: true, openWorldHint: false },
    },
    ({ projectId }) => request(base(projectId) + '/outreach/sender'),
  );
  server.registerTool(
    'save_outreach_sender',
    {
      description:
        "Save who pitches are from, with the person's own details only. Every draft or approved pitch gets the new footer and goes back to draft, so the person approves it again.",
      inputSchema: {
        ...project,
        name: z.string().min(1).max(120),
        company: z.string().min(1).max(120).nullable().optional(),
        postalAddress: z.string().min(1).max(300).nullable().optional(),
        optOut: z.string().min(1).max(300).nullable().optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, ...body }) => request(base(projectId) + '/outreach/sender', body, undefined, 'PUT'),
  );
  server.registerTool(
    'prepare_pitch',
    {
      description:
        'Start an empty pitch for a shortlisted prospect. Pinler reads the page once so quotes can be checked against it. The recipient defaults to an address the page shows and the proposed page to the product website. Asking again returns the open pitch, and reads the page again when it could not be read before. Nothing is sent. Once a pitch to the prospect was sent, its thread holds what comes next: see list_outreach.',
      inputSchema: {
        ...project,
        prospectId: z.uuid(),
        kind: z.enum(kinds).optional(),
        recipient: z.email().optional(),
        recipientName: z.string().min(1).max(120).optional(),
        targetUrl: z.url().optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId, ...body }) => request(base(projectId) + '/pitches', body),
  );
  server.registerTool(
    'list_pitches',
    {
      description:
        'List pitches, the latest changed first, with their checks and state (draft, approved, sent, skipped). Counts give how many are in each state.',
      inputSchema: {
        ...project,
        state: z.enum(['draft', 'approved', 'sent', 'skipped']).optional(),
        prospectId: z.uuid().optional(),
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
      return request(base(projectId) + '/pitches?' + params.toString());
    },
  );
  server.registerTool(
    'get_pitch',
    {
      description:
        'Read one pitch with its checks, its content hash and the page text it was prepared from. Quote the page word for word: a quote that is not on it blocks the approval.',
      inputSchema: pitch,
      annotations: { readOnlyHint: true, openWorldHint: false },
    },
    ({ projectId, pitchId }) => request(pitchPath(projectId, pitchId)),
  );
  server.registerTool(
    'update_pitch',
    {
      description:
        'Change the kind, the recipient (null removes it), the greeting name, the proposed page of the project\'s own site, the subject or the text, sending the revision read. A change to what is sent drops the approval.',
      inputSchema: {
        ...pitch,
        revision: z.int().min(1),
        kind: z.enum(kinds).optional(),
        recipient: z.email().nullable().optional(),
        recipientName: z.string().min(1).max(120).nullable().optional(),
        targetUrl: z.url().optional(),
        subject: z.string().max(200).optional(),
        body: z.string().max(5000).optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, pitchId, ...body }) => request(pitchPath(projectId, pitchId), body, undefined, 'PATCH'),
  );
  server.registerTool(
    'submit_pitch_draft',
    {
      description:
        'Hand over a pitch you wrote: the subject and plain text body, without a signature (Pinler adds the sender footer), sending the revision read. Quote the page word for word, link the proposed page, offer no money and use only facts the product profile gives.',
      inputSchema: {
        ...pitch,
        revision: z.int().min(1),
        subject: z.string().min(1).max(200),
        body: z.string().min(1).max(5000),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, pitchId, ...body }) => request(pitchPath(projectId, pitchId) + '/draft', body),
  );
  server.registerTool(
    'write_pitch',
    {
      description:
        'Ask Pinler to write the pitch with a writing model the workspace connected (list_content_writers). It spends tokens on that account, so ask the person first. Needs a product profile. Read the pitch with get_pitch until writing is done or failed.',
      inputSchema: { ...pitch, writerId: z.string().regex(/^[a-z][a-z0-9-]{1,63}$/) },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId, pitchId, writerId }) => request(pitchPath(projectId, pitchId) + '/write', { writerId }),
  );
  server.registerTool(
    'approve_pitch',
    {
      description:
        "Approve exactly the version read, by its content hash, once no blocking check is left. Show the person the full text with its footer and checks first, and approve only on their yes to that text.",
      inputSchema: { ...pitch, contentHash },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, pitchId, contentHash: hash }) => request(pitchPath(projectId, pitchId) + '/approve',
      { contentHash: hash }),
  );
  server.registerTool(
    'approve_pitches',
    {
      description:
        'Approve several pitches at once, each exactly in the version read, by its content hash. Show the person every '
        + 'full text with its footer and checks first, and approve only on their yes to those texts. A pitch that changed, '
        + 'is closed or still has a blocking check is skipped with the reason.',
      inputSchema: {
        ...project,
        pitches: z.array(z.object({ pitchId: z.uuid(), contentHash })).min(1).max(50),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, pitches }) => request(base(projectId) + '/pitches/approve', { pitches }),
  );
  server.registerTool(
    'get_pitch_handoff',
    {
      description:
        'Get the approved pitch to send: the recipient, subject and full text, and a mailto address when the whole text fits in one. Pinler sends nothing. Send it only on the person\'s yes, from their own mail app or your own mail tool, then record it with record_pitch_sent.',
      inputSchema: pitch,
      annotations: { readOnlyHint: true, openWorldHint: false },
    },
    ({ projectId, pitchId }) => request(pitchPath(projectId, pitchId) + '/handoff'),
  );
  server.registerTool(
    'record_pitch_sent',
    {
      description:
        'Record that the approved pitch was sent, and how: from the mail app, copied, or by an agent. Pass the content hash of the hand-off that was sent; another hash is refused.',
      inputSchema: {
        ...pitch,
        contentHash,
        via: z.enum(['mail-app', 'copy', 'agent']),
        note: z.string().min(1).max(300).optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, pitchId, ...body }) => request(pitchPath(projectId, pitchId) + '/sent', body),
  );
  server.registerTool(
    'skip_pitch',
    {
      description: 'Close a draft or approved pitch with the reason the person gave. A new pitch can be prepared later.',
      inputSchema: { ...pitch, reason: z.string().min(1).max(300) },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId, pitchId, reason }) => request(pitchPath(projectId, pitchId) + '/skip', { reason }),
  );
}
