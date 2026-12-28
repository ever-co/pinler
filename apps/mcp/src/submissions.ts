import type { ToolRegistry } from './integration-tools.js';
import type { CallToolResult } from '@modelcontextprotocol/sdk/types.js';
import { z } from 'zod';

type Request = (path: string, body?: unknown, key?: string, method?: 'PUT' | 'PATCH' | 'DELETE') => Promise<CallToolResult>;

const projectId = z.uuid();
const submissionId = z.uuid();
const page = {
  limit: z.number().int().min(1).max(200).optional(),
  offset: z.number().int().min(0).max(2147483647).optional(),
};
const productKinds = [
  'mcp-server', 'ai-agent', 'library', 'cli', 'developer-tool', 'web-app', 'saas', 'api', 'dataset', 'plugin',
  'mobile-app', 'desktop-app', 'template', 'other',
] as const;
const submissionStates = [
  'draft', 'approved', 'sending', 'uncertain', 'needs_you', 'sent', 'accepted', 'listed', 'declined', 'failed',
  'skipped', 'withdrawn', 'removed',
] as const;
const destinationId = z
  .string()
  .regex(/^(github|registry|directory|platform):[a-z0-9][a-z0-9._/-]{0,158}$/)
  .describe('Destination id from search_destinations or recommend_destinations, such as github:owner/repo.');

function query(values: Record<string, string | number | undefined>) {
  const params = new URLSearchParams();
  for (const [name, value] of Object.entries(values)) {
    if (value !== undefined) params.set(name, String(value));
  }
  const text = params.toString();
  return text ? '?' + text : '';
}

export function registerSubmissions(server: ToolRegistry, request: Request) {
  const project = (id: string) => '/projects/' + id;
  const submission = (id: string, item: string) => project(id) + '/submissions/' + item;
  server.registerTool(
    'get_product_profile',
    {
      description: 'Read the product profile that every submission is prepared from, with the GitHub facts last read for it.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request(project(id) + '/profile'),
  );
  server.registerTool(
    'save_product_profile',
    {
      description:
        'Create or replace the product profile. Write the summary the way a list entry describes the product, in one sentence. Any change raises the revision.',
      inputSchema: {
        projectId,
        name: z.string().trim().min(1).max(160),
        kind: z.enum(productKinds),
        summary: z.string().trim().min(1).max(500),
        description: z.string().trim().min(1).max(2000),
        websiteUrl: z.url({ protocol: /^https$/ }).max(2048).nullable().optional(),
        repositoryUrl: z
          .string()
          .regex(/^https:\/\/github\.com\/[A-Za-z0-9][A-Za-z0-9-]{0,38}\/[A-Za-z0-9._-]{1,100}\/?$/)
          .nullable()
          .optional(),
        license: z.string().trim().min(1).max(80).nullable().optional(),
        pricing: z.enum(['free', 'freemium', 'paid', 'open-source']),
        openSource: z.boolean(),
        categories: z.array(z.string().min(1).max(60)).max(12).optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, ...profile }) => request(project(id) + '/profile', profile, undefined, 'PUT'),
  );
  server.registerTool(
    'refresh_repository_facts',
    {
      description: 'Read public facts about the profile repository on GitHub: stars, age, licence and releases.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId: id }) => request(project(id) + '/profile/facts', {}),
  );
  server.registerTool(
    'search_destinations',
    {
      description:
        'Search the catalog of curated lists, registries, directories and launch platforms, with how each one takes entries.',
      inputSchema: {
        query: z.string().max(120).optional(),
        kind: z.enum(['curated-list', 'registry', 'directory', 'launch-platform']).optional(),
        ...page,
      },
      annotations: { readOnlyHint: true },
    },
    ({ query: text, kind, limit, offset }) => request('/destinations' + query({ q: text, kind, limit, offset })),
  );
  server.registerTool(
    'get_destination',
    {
      description: 'Read one destination with its full playbook: target file, entry format, requirements and rules.',
      inputSchema: { destinationId },
      annotations: { readOnlyHint: true },
    },
    ({ destinationId: id }) => request('/destinations/lookup' + query({ id })),
  );
  server.registerTool(
    'recommend_destinations',
    {
      description:
        'Rank destinations for the product profile. Each one comes with the reasons for its score, unmet requirements and listings it needs first. '
        + "A destination whose own site the project's AI answers cited in the last 90 days ranks higher and says how often. "
        + "siteMetrics gives the site's referring domains and monthly visits from the project's newest backlinks and domain runs, with the day "
        + 'each was read; to measure a site, call estimate_research, show the cost to the person, then run_research with its site as target.',
      inputSchema: {
        projectId,
        goal: z.enum(['fit', 'authority', 'reach']).optional()
          .describe('fit (default) orders by score; authority by referring domains and reach by visits a month, measured sites first.'),
        ...page,
      },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, goal, limit, offset }) => request(project(id) + '/destination-recommendations' + query({ goal, limit, offset })),
  );
  server.registerTool(
    'list_destination_candidates',
    {
      description:
        "List sites the project's AI answers cited in the last 90 days that the destination catalog has no playbook for, with how many times. "
        + 'Sites with a playbook, GitHub and the product\'s own sites are left out. Review a site before proposing it for the catalog.',
      inputSchema: { projectId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, limit, offset }) => request(project(id) + '/destination-candidates' + query({ limit, offset })),
  );
  server.registerTool(
    'get_submission_campaign',
    {
      description:
        "Read the product's campaign: its goal, size and pace, every target with its state, and the entries due now. "
        + 'A due target says what it needs next: prepare (prepare_submission), approve (show the entry, then approve_submission) '
        + 'or send. The campaign is null until save_submission_campaign creates it.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request(project(id) + '/submission-campaign'),
  );
  server.registerTool(
    'save_submission_campaign',
    {
      description:
        'Create or replace the campaign. Saving proposes destinations from the top of the goal ranking until the list reaches '
        + 'its size; approved and dropped targets keep their state. The pace caps how many entries come due in each window. '
        + 'Nothing is prepared or sent.',
      inputSchema: {
        projectId,
        goal: z.enum(['fit', 'authority', 'reach']).optional().describe('Ranking that orders the targets. Defaults to fit.'),
        size: z.number().int().min(1).max(200).optional().describe('Targets to aim at, approved ones included. Defaults to 25.'),
        paceCount: z.number().int().min(1).max(100).describe('Entries that may go out in each window.'),
        pacePer: z.enum(['day', 'week']).describe('The window: the last 24 hours or the last 7 days.'),
        paused: z.boolean().optional().describe('A paused campaign keeps its targets and has nothing due.'),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, ...campaign }) => request(project(id) + '/submission-campaign', campaign, undefined, 'PUT'),
  );
  server.registerTool(
    'decide_campaign_target',
    {
      description:
        'Approve or drop one campaign target, as the person decided. A destination outside the list joins it at the end. '
        + 'Approving a target makes it due under the pace; its entry still needs its own approval before anything is sent.',
      inputSchema: { projectId, destinationId, decision: z.enum(['approve', 'drop']) },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, ...decision }) => request(project(id) + '/submission-campaign/targets', decision),
  );
  server.registerTool(
    'approve_campaign_targets',
    {
      description: 'Approve every proposed target of the campaign at once, after the person agreed to the whole list.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id }) => request(project(id) + '/submission-campaign/approve-all', {}),
  );
  server.registerTool(
    'list_linked_lists',
    {
      description:
        'List GitHub lists that the curated lists this project prepared entries for link to, with the lists that link to each one, '
        + 'most linked first. Lists with a playbook and the product\'s own repository are left out. Each comes from Pinler\'s '
        + 'newest reading of a list it prepared an entry for. Review a list before proposing it for the catalog.',
      inputSchema: { projectId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, limit, offset }) => request(project(id) + '/destination-candidates/lists' + query({ limit, offset })),
  );
  server.registerTool(
    'prepare_submission',
    {
      description:
        'Prepare the exact entry for one destination from the product profile. Nothing is sent. Show the person the change, the problems and the checklist. '
        + 'A duplicate problem means the destination already shows the product, in its list or in its own search: tell the person instead of sending it again.',
      inputSchema: {
        projectId,
        destinationId,
        section: z.string().min(1).max(160).optional().describe('Heading of the list section the product belongs in.'),
        requestKey: z.string().regex(/^[A-Za-z0-9_:.-]{1,160}$/).optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: true },
    },
    ({ projectId: id, requestKey, ...body }) => request(project(id) + '/submissions', body, requestKey),
  );
  server.registerTool(
    'list_submissions',
    {
      description: 'List submissions, most recently changed first, optionally in one state.',
      inputSchema: { projectId, state: z.enum(submissionStates).optional(), ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, state, limit, offset }) => request(project(id) + '/submissions' + query({ state, limit, offset })),
  );
  server.registerTool(
    'get_submission_summary',
    {
      description: 'Count submissions by stage: prepared, sending, waiting on the person, sent, accepted, listed and closed. ownSite gives the referring domains and monthly visits of the product site before the first entry went out and now; measure the site with estimate_research and run_research (backlinks and domain, target ownSite.site) to add a reading.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request(project(id) + '/submissions/summary'),
  );
  server.registerTool(
    'get_submission_report',
    {
      description:
        'List every entry of the project, oldest first, for a results report: the destination, where the entry stands, '
        + 'the address it was sent or listed at, when it was prepared and first sent, since when it is in its current state, '
        + 'when Pinler last checked it, and for a live listing the link it gives the product and whether search engines '
        + 'may index its page.',
      inputSchema: { projectId, ...page },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, limit, offset }) => request(project(id) + '/submissions/report' + query({ limit, offset })),
  );
  server.registerTool(
    'get_submission_report_share',
    {
      description: 'Say whether a read-only link to the results report is live, and until when.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request(project(id) + '/submissions/report/share'),
  );
  server.registerTool(
    'share_submission_report',
    {
      description:
        'Issue a read-only link to the results report for someone outside the workspace, such as a client. It returns a token shown only once; the link is the workspace address followed by /shared/submissions/{projectId}#{token}. Whoever holds it reads the product name, kind and summary, the figures read on the product site and every report line until it expires after hours (default 168, at most 720). A new link replaces the previous one. Ask the person first and give the link only to the reader they name.',
      inputSchema: { projectId, hours: z.number().int().min(1).max(720).optional() },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId: id, hours }) => request(project(id) + '/submissions/report/share', { hours }),
  );
  server.registerTool(
    'revoke_submission_report_share',
    {
      description: 'Stop the read-only link to the results report at once.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id }) => request(project(id) + '/submissions/report/share', undefined, undefined, 'DELETE'),
  );
  server.registerTool(
    'get_listing_badge',
    {
      description:
        "Say whether the product's public listing badge is on. The badge image is the workspace address followed by "
        + '/listed/{badgeId}/badge.svg, and the page that proves each listing is /listed/{badgeId}.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id }) => request(project(id) + '/submissions/badge'),
  );
  server.registerTool(
    'enable_listing_badge',
    {
      description:
        'Turn on a public badge for a README or a website that says on how many sites the product is listed. Anyone can then read '
        + "the product's name, kind and summary and, for each listed entry, its destination, address and dates; drafts and closed "
        + 'entries stay private. Calling it again gives the badge a new address and the previous image stops working at once. '
        + 'Ask the person first.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: false, openWorldHint: false },
    },
    ({ projectId: id }) => request(project(id) + '/submissions/badge', {}),
  );
  server.registerTool(
    'disable_listing_badge',
    {
      description: 'Turn off the public listing badge at once. Every place that shows its image shows a broken image until it is removed.',
      inputSchema: { projectId },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id }) => request(project(id) + '/submissions/badge', undefined, undefined, 'DELETE'),
  );
  server.registerTool(
    'get_submission',
    {
      description: 'Read a submission with the prepared change and its history.',
      inputSchema: { projectId, submissionId },
      annotations: { readOnlyHint: true },
    },
    ({ projectId: id, submissionId: item }) => request(submission(id, item)),
  );
  server.registerTool(
    'update_submission_draft',
    {
      description:
        'Choose the list section or rewrite the entry of a draft. For a Markdown list the entry is the line itself, without the bullet. For the MCP registry it is the description in server.json. For any other destination it is the summary that destination shows, so it can follow the checklist of that destination. Where the checklist says the destination refuses generated text, use only words the person wrote. The change is prepared again and a different result clears an earlier approval. A null entry returns to the generated one.',
      inputSchema: {
        projectId,
        submissionId,
        section: z.string().min(1).max(160).nullable().optional(),
        entry: z.string().min(1).max(1000).nullable().optional(),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId: id, submissionId: item, ...body }) => request(submission(id, item), body, undefined, 'PATCH'),
  );
  server.registerTool(
    'suggest_submission_summary',
    {
      description:
        'Ask a writing model the workspace connected (list_content_writers) for a summary that fits the length limit and checklist of this destination, written from the product profile only. It spends tokens on the workspace account, so ask the person first. Nothing is saved: show the summary to the person, then keep it with update_submission_draft using the returned entry. Refused where the destination forbids generated text.',
      inputSchema: { projectId, submissionId, writerId: z.string().regex(/^[a-z][a-z0-9-]{1,63}$/) },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: false, openWorldHint: true },
    },
    ({ projectId: id, submissionId: item, writerId }) => request(submission(id, item) + '/summary-suggestion', { writerId }),
  );
  server.registerTool(
    'refresh_submission',
    {
      description: 'Prepare a draft again against the destination as it is now, for example after the list changed. '
        + 'Where the destination has a public search, it is searched again for the product.',
      inputSchema: { projectId, submissionId },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId: id, submissionId: item }) => request(submission(id, item) + '/refresh', {}),
  );
  server.registerTool(
    'withdraw_submission',
    {
      description: 'Withdraw a submission that has not been sent. The destination can be prepared again later.',
      inputSchema: { projectId, submissionId },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, submissionId: item }) => request(submission(id, item) + '/withdraw', {}),
  );
  server.registerTool(
    'skip_submission',
    {
      description: 'Record that the person decided not to submit a prepared draft.',
      inputSchema: { projectId, submissionId },
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, submissionId: item }) => request(submission(id, item) + '/skip', {}),
  );
  server.registerTool(
    'approve_submission',
    {
      description:
        'Approve a prepared entry after the person has read it. Pass the contentHash of the version they saw: a changed entry is refused and needs a new review.',
      inputSchema: { projectId, submissionId, contentHash: z.string().regex(/^[a-f0-9]{64}$/) },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, submissionId: item, contentHash }) => request(submission(id, item) + '/approve', { contentHash }),
  );
  server.registerTool(
    'get_submission_handoff',
    {
      description:
        'Read an approved entry with the steps to send it from the GitHub login on this machine, and the prefilled link for sending it by hand. Pinler never receives that login.',
      inputSchema: { projectId, submissionId },
      annotations: { readOnlyHint: true, openWorldHint: false },
    },
    ({ projectId: id, submissionId: item }) => request(submission(id, item) + '/handoff'),
  );
  server.registerTool(
    'list_submission_replacements',
    {
      description:
        'For an entry the destination removed or declined, suggest up to three destinations to try instead, from the same ranking as recommend_destinations. '
        + 'Destinations of the same kind come first; any destination the project already has an entry for, does not qualify for or needs another listing for first is left out. '
        + 'Prepare one with prepare_submission.',
      inputSchema: { projectId, submissionId },
      annotations: { readOnlyHint: true, openWorldHint: false },
    },
    ({ projectId: id, submissionId: item }) => request(submission(id, item) + '/replacements'),
  );
  server.registerTool(
    'record_submission_result',
    {
      description:
        'Record the pull request, issue, registry or listing address after sending an approved entry. Repeating the same address changes nothing. '
        + "For a form, a page on the destination's own site is its listing page, which Pinler follows; the form's own page and any page elsewhere are a confirmation. "
        + 'After a confirmation, record the listing page once the destination shows the product. Until that page shows the product, recording another page on the site replaces it.',
      inputSchema: {
        projectId,
        submissionId,
        url: z.url().max(500).describe('Such as https://github.com/owner/list/pull/123, or the registry address the handoff names.'),
      },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false },
    },
    ({ projectId: id, submissionId: item, url }) => request(submission(id, item) + '/result', { url, route: 'agent' }),
  );
  server.registerTool(
    'check_submission',
    {
      description:
        'Read where a sent entry stands now. A merged pull request or completed issue moves the entry to accepted, a closed one to declined, and a request for changes or a maintainer comment to needs_you. A server published to the MCP registry moves to listed once the registry shows it, and to removed if the registry deletes it. A directory listing page moves to listed once it mentions the product, and to removed if the page goes away. For a listing page it also records the first link on the page to the website or repository of the product, with its rel words such as nofollow, ugc or sponsored, as detail.link, and detail.indexable, false when the page asks search engines not to index it, on the listed event and on a linked event whenever either changes. Pinler also checks sent entries on a schedule.',
      inputSchema: { projectId, submissionId },
      annotations: { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: true },
    },
    ({ projectId: id, submissionId: item }) => request(submission(id, item) + '/check', {}),
  );
  server.registerTool(
    'get_github_connection',
    {
      description:
        'Read which GitHub account, if any, sends this workspace\'s approved entries. A person connects it in the workspace under Workspace providers; an agent never handles the token.',
      inputSchema: {},
      annotations: { readOnlyHint: true },
    },
    () => request('/github-connection'),
  );
  server.registerTool(
    'disconnect_github',
    {
      description: 'Forget the GitHub account connected to this workspace. Entries already sent stay open on GitHub.',
      inputSchema: {},
      annotations: { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: false },
    },
    () => request('/github-connection', undefined, undefined, 'DELETE'),
  );
}
