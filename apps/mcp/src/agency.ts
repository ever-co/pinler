import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { z } from 'zod';

type Request = (path: string, body?: unknown, key?: string, method?: 'PATCH' | 'DELETE') => Promise<CallToolResult>;

export function registerAgency(server: ToolRegistry, request: Request) {
  const project = { projectId: z.uuid() };
  const report = { ...project, reportId: z.uuid() };
  const page = { limit: z.int().min(1).max(200).optional(), offset: z.int().min(0).max(2147483647).optional() };
  const invitation = z.string().regex(/^pinv_[A-Za-z0-9_-]{43}$/);
  const read = { readOnlyHint: true };
  const write = { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false };
  const revoke = { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false };
  const reports = (projectId: string) => '/projects/' + projectId + '/agency-reports';
  const approvals = (projectId: string) => '/projects/' + projectId + '/agency-approvals';
  const paged = (path: string, limit = 50, offset = 0) => path + '?limit=' + limit + '&offset=' + offset;

  server.registerTool(
    'create_agency_report',
    {
      description: 'Create an agency report that combines aggregate answer citation coverage approved by other projects.',
      inputSchema: { ...project, title: z.string().trim().min(1).max(100) },
      annotations: write,
    },
    ({ projectId, title }) => request(reports(projectId), { title }),
  );
  server.registerTool(
    'issue_agency_invitation',
    {
      description:
        'Issue an invitation code, valid for 7 days, that another project uses to approve sharing with this report. It replaces the previous code. Give it only to that project owner.',
      inputSchema: report,
      annotations: write,
    },
    ({ projectId, reportId }) => request(reports(projectId) + '/' + reportId + '/invitation', {}),
  );
  server.registerTool(
    'revoke_agency_invitation',
    {
      description: 'Stop accepting the current invitation code. Approvals already given stay in place.',
      inputSchema: report,
      annotations: revoke,
    },
    ({ projectId, reportId }) =>
      request(reports(projectId) + '/' + reportId + '/invitation', undefined, undefined, 'DELETE'),
  );
  server.registerTool(
    'list_agency_sources',
    {
      description: 'List the projects that approved sharing with this agency report, with their labels and approval identifiers.',
      inputSchema: { ...report, ...page },
      annotations: read,
    },
    ({ projectId, reportId, limit, offset }) =>
      request(paged(reports(projectId) + '/' + reportId + '/sources', limit, offset)),
  );
  server.registerTool(
    'issue_agency_share',
    {
      description:
        'Issue a read-only share token showing aggregate coverage from the selected approvals. It expires after hours (default 168, at most 720) and replaces the previous token. Give it only to the intended reader.',
      inputSchema: {
        ...report,
        approvalIds: z
          .array(z.uuid())
          .min(1)
          .max(20)
          .refine((ids) => new Set(ids).size === ids.length, 'Give each approval id once.'),
        hours: z.int().min(1).max(720).optional(),
      },
      annotations: write,
    },
    ({ projectId, reportId, ...body }) => request(reports(projectId) + '/' + reportId + '/share', body),
  );
  server.registerTool(
    'revoke_agency_share',
    {
      description: 'Revoke the current share token immediately.',
      inputSchema: report,
      annotations: revoke,
    },
    ({ projectId, reportId }) =>
      request(reports(projectId) + '/' + reportId + '/share', undefined, undefined, 'DELETE'),
  );
  server.registerTool(
    'preview_agency_invitation',
    {
      description:
        'From the project asked to share, read which agency report an invitation code belongs to and which dataset it would share. Nothing is approved.',
      inputSchema: { ...project, token: invitation },
      annotations: read,
    },
    ({ projectId, token }) => request('/projects/' + projectId + '/agency-invitations/preview', { token }),
  );
  server.registerTool(
    'approve_agency_source',
    {
      description:
        "Approve sharing this project's aggregate answer citation coverage with the agency report of the invitation, under a label the agency sees. Only aggregate counts are shared, and the approval can be withdrawn.",
      inputSchema: { ...project, reportId: z.uuid(), token: invitation, label: z.string().trim().min(1).max(80) },
      annotations: write,
    },
    ({ projectId, ...body }) => request(approvals(projectId), { ...body, dataset: 'answer-citation-evidence' }),
  );
  server.registerTool(
    'list_agency_approvals',
    {
      description: 'List the agency reports this project currently shares with.',
      inputSchema: { ...project, ...page },
      annotations: read,
    },
    ({ projectId, limit, offset }) => request(paged(approvals(projectId), limit, offset)),
  );
  server.registerTool(
    'withdraw_agency_approval',
    {
      description: 'Stop sharing this project with an agency report.',
      inputSchema: { ...project, approvalId: z.uuid() },
      annotations: revoke,
    },
    ({ projectId, approvalId }) => request(approvals(projectId) + '/' + approvalId, undefined, undefined, 'DELETE'),
  );
}
