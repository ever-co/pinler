// SPDX-License-Identifier: Apache-2.0
// The submissions of the stand-in: one project describes its product and has entries in each step, from a draft to a
// listing and a refusal; the other has no profile yet. Every destination and address is made up.
import type { Project } from '@ever-pinler/runtime-api-client';
import { answerLocal, type LocalState } from './local-listings.ts';
import { answerJournalists } from './press-journalists.ts';
import { answerPress } from './press.ts';
import type {
  CampaignTarget,
  DestinationRecommendation,
  DestinationProposal,
  DestinationSummary,
  DestinationTerms,
  GitHubConnection,
  PressPickup,
  PressRelease,
  ProductProfile,
  ProductProfileInput,
  SubmissionCampaign,
  SubmissionCampaignInput,
  SharedSubmissionReport,
  SubmissionDetail,
  SubmissionEvent,
  SubmissionReportLine,
  SubmissionReportShare,
  SubmissionSummarySuggestion,
} from '@ever-pinler/runtime-api-client/api';

type Answer = { status: number; value: unknown };
type Entry = SubmissionDetail;

/** What a test changed: the profiles it saved, the entries it prepared, approved or sent, and the campaigns it planned. */
export interface SubmissionsState {
  profiles: Record<string, ProductProfile>;
  entries: Record<string, Entry[]>;
  campaigns: Record<string, SubmissionCampaign>;
  /** The live link of each project's report: its token and when it stops working. */
  shares: Record<string, { token: string; expiresAt: string }>;
  /** The live badge of each project: its public id and since when. */
  badges: Record<string, { badgeId: string; createdAt: string }>;
  /** The GitHub account of the workspace, which sends the entries of a list that lets Pinler open the pull request. */
  github: GitHubConnection;
  /** The destinations the workspace proposed for the catalog, the newest first. */
  proposals: DestinationProposal[];
  /** The press releases of each project. */
  press: Record<string, PressRelease[]>;
  /** The business of each project on local directories. */
  local: Record<string, LocalState>;
  /** The pages each press release went live on. */
  pickups: Record<string, PressPickup[]>;
  made: number;
}

const created = '2026-12-01T09:00:00Z';
const changed = '2026-12-18T09:00:00Z';

function destination(
  id: string,
  name: string,
  kind: DestinationSummary['kind'],
  method: DestinationSummary['method'],
  automation: DestinationSummary['automation'] = 'prepared',
): DestinationSummary {
  const host = id.split(':')[1] ?? id;
  return {
    id,
    name,
    kind,
    method,
    url: method.startsWith('github') ? `https://github.com/${host}` : `https://${host}.example.com`,
    accepts: ['api', 'library', 'web-app'],
    automation,
    cost: 'free',
    generatedText: 'allowed',
    stale: false,
    topics: ['food'],
    verifiedAt: '2026-12-10',
  };
}

// A list that lets Pinler open the pull request with the workspace's GitHub account.
const awesomeMenus = destination('github:menu-lists/awesome-menus', 'Awesome Menus', 'curated-list', 'github-pull-request', 'automatic');
const menuTools = destination('directory:menu-tools', 'Menu Tools', 'directory', 'web-form');
const cafeLaunches = destination('launch:cafe-launches', 'Cafe Launches', 'launch-platform', 'web-form');
const foodApis = destination('github:food-apis/public-food-apis', 'Public Food APIs', 'curated-list', 'github-issue');
const apiShelf = destination('directory:api-shelf', 'API Shelf', 'directory', 'web-form');
const devPicks = destination('directory:dev-picks', 'Dev Picks', 'directory', 'web-form');
const techWeekly = destination('launch:cafe-tech-weekly', 'Cafe Tech Weekly', 'launch-platform', 'web-form');
const destinations = [awesomeMenus, menuTools, cafeLaunches, foodApis, apiShelf, devPicks, techWeekly];

const unread: DestinationTerms = {
  operator: null,
  plans: [],
  signIn: null,
  botCheck: false,
  formHost: null,
  backlink: null,
  linkKind: null,
  launch: null,
  steps: [],
};

// What the pages of two destinations say about their terms; nobody read those of the others.
const terms: Record<string, DestinationTerms> = {
  [menuTools.id]: {
    ...unread,
    operator: 'Harbor Listings',
    plans: [
      { name: 'Free with their badge', price: 0, currency: null, period: null, from: false, linkKind: 'followed' },
      { name: 'Fast lane', price: 19, currency: 'USD', period: 'once', from: false, linkKind: null },
    ],
    signIn: { required: true, providers: ['google', 'github'] },
    botCheck: true,
    formHost: 'forms.example.net',
    backlink: { required: 'free-route', kind: 'badge', where: 'homepage', checkAfterDays: 7 },
    linkKind: 'followed-if',
  },
  [cafeLaunches.id]: { ...unread, launch: { kind: 'queue', cohort: 'week' }, steps: [{ kind: 'vote', count: 3 }] },
};

const website = 'https://harbor-cafe.example.com';

function profileOf(projectId: string): ProductProfile {
  return {
    projectId,
    revision: 3,
    name: 'Harbor Menu',
    kind: 'api',
    summary: 'Read the menu and opening hours of a cafe from any app.',
    description: 'Harbor Menu serves the menu, prices and opening hours of a cafe as JSON, kept in step with the counter.',
    websiteUrl: website,
    repositoryUrl: 'https://github.com/harbor-example/harbor-menu',
    license: 'MIT',
    pricing: 'open-source',
    openSource: true,
    categories: ['food', 'menus'],
    facts: {
      archived: false,
      createdAt: '2025-03-14T10:00:00Z',
      firstReleaseAt: '2025-04-02T10:00:00Z',
      forks: 9,
      license: 'MIT',
      pushedAt: '2026-12-15T10:00:00Z',
      releaseCount: 6,
      stars: 128,
    },
    factsReadAt: changed,
    createdAt: created,
    updatedAt: changed,
  };
}

function event(entry: Pick<Entry, 'id' | 'state'>, kind: string, detail: Record<string, unknown>, at = changed): SubmissionEvent {
  return { id: `${entry.id}-${kind}`, submissionId: entry.id, kind, state: entry.state, detail, createdAt: at };
}

function entryOf(projectId: string, id: string, target: DestinationSummary, state: Entry['state'], change: Entry['change']): Entry {
  return {
    id,
    projectId,
    destinationId: target.id,
    destination: target,
    destinationRevision: 1,
    profileRevision: 3,
    state,
    change: { destinationId: target.id, destinationRevision: 1, method: target.method, automation: target.automation, checklist: [], ...change },
    contentHash: `hash-${id}`,
    problems: [],
    sections: [],
    section: null,
    entryOverride: null,
    descriptionOverride: null,
    plan: null,
    createdAt: created,
    updatedAt: changed,
    events: [],
  };
}

const line = (name: string, summary: string) => `- [${name}](https://github.com/harbor-example/harbor-menu) - ${summary}`;

function entriesOf(projectId: string): Entry[] {
  const draft = entryOf(projectId, 'awesome-menus', awesomeMenus, 'draft', {
    repository: 'menu-lists/awesome-menus',
    base: { branch: 'main', sha: 'f00d' },
    file: 'README.md',
    entry: line('Harbor Menu', 'Read the menu and opening hours of a cafe from any app.'),
    line: 14,
    before: '- [Bistro Board](https://bistro.example.com) - Daily specials on a screen.',
    after: '- [Kettle Times](https://kettle.example.com) - Tea timers for cafes.',
    section: 'APIs',
    pullRequest: { title: 'Add Harbor Menu', body: 'Adds Harbor Menu to the APIs section.' },
    checklist: [
      'The project has a licence.',
      'The entry keeps the alphabetical order of its section.',
      'Rules: https://github.com/menu-lists/awesome-menus/blob/main/CONTRIBUTING.md',
    ],
  });
  draft.sections = ['APIs', 'Apps', 'Libraries'];
  draft.section = 'APIs';
  const search = { url: 'https://github.com/menu-lists/awesome-menus/search?q=Harbor%20Menu', state: 'not-seen' };
  draft.events = [event(draft, 'prepared', { contentHash: draft.contentHash, search })];

  const approved = entryOf(projectId, 'menu-tools', menuTools, 'approved', {
    form: { url: 'https://menu-tools.example.com/submit' },
    summary: 'Read the menu and opening hours of a cafe from any app.',
    checklist: ['Use a square logo of at least 256 pixels.'],
  });
  approved.approvedHash = approved.contentHash;

  const listed = entryOf(projectId, 'cafe-launches', cafeLaunches, 'listed', { form: { url: 'https://cafe-launches.example.com/submit' } });
  listed.receipt = { kind: 'listing', url: 'https://cafe-launches.example.com/harbor-menu' };
  listed.route = 'manual';
  listed.lastCheckedAt = changed;
  listed.events = [
    event(listed, 'linked', { url: listed.receipt.url, link: { href: website, rel: ['nofollow', 'noopener'] }, indexable: true }),
    event(listed, 'sent', {}, '2026-12-04T09:00:00Z'),
  ];

  const declined = entryOf(projectId, 'public-food-apis', foodApis, 'declined', {
    repository: 'food-apis/public-food-apis',
    issue: { repository: 'food-apis/public-food-apis', title: 'Add Harbor Menu', body: 'Harbor Menu serves cafe menus as JSON.' },
  });
  declined.receipt = { kind: 'issue', number: 42, url: 'https://github.com/food-apis/public-food-apis/issues/42' };
  declined.route = 'agent';
  return [draft, approved, listed, declined];
}

export function createSubmissions(projects: readonly Project[]): SubmissionsState {
  const harbor = projects.find(({ id }) => id === 'harbor-cafe');
  const github = { connected: false, login: null, connectedAt: null, storageAvailable: true, sendingOff: null };
  if (!harbor) return { profiles: {}, entries: {}, campaigns: {}, shares: {}, badges: {}, github, proposals: [], press: {}, local: {}, pickups: {}, made: 0 };
  return {
    profiles: { [harbor.id]: profileOf(harbor.id) },
    entries: { [harbor.id]: entriesOf(harbor.id) },
    campaigns: {},
    shares: {},
    badges: {},
    github,
    // One of them has been written into the catalog since.
    proposals: [
      {
        id: 'proposal-cafe-launches',
        kind: 'site',
        key: 'cafe-launches.example.com',
        url: 'https://cafe-launches.example.com',
        takes: 'Apps and tools for cafes.',
        rulesUrl: 'https://cafe-launches.example.com/rules',
        proposedAt: created,
        destination: { id: 'launch:cafe-launches', name: 'Cafe Launches' },
      },
    ],
    press: {},
    local: {},
    pickups: {},
    made: 0,
  };
}

const reading = (value: number, readAt: string, runId: string) => ({ value, readAt, runId });

// The weekly look found two cited sites, one of them this week, and a list once an entry links to it.
function foundOf(entries: readonly Entry[]) {
  const found = (kind: string, key: string, url: string, mentions: number, firstSeenAt: string, isNew: boolean) => ({
    kind,
    key,
    url,
    mentions,
    firstSeenAt,
    lastSeenAt: '2026-12-15T06:00:00Z',
    isNew,
  });
  const sites = [
    found('site', 'menus.example.com', 'https://menus.example.com', 4, '2026-12-15T06:00:00Z', true),
    found('site', 'cafe-guide.example.com', 'https://cafe-guide.example.com', 1, '2026-12-01T06:00:00Z', false),
  ];
  const lists = entries.length ? [found('list', 'menu-lists/awesome-coffee', 'https://github.com/menu-lists/awesome-coffee', 1, '2026-12-08T06:00:00Z', false)] : [];
  return { lookedAt: '2026-12-15T06:00:00Z', nextLookAt: '2026-12-22T06:00:00Z', destinations: [...sites, ...lists] };
}

// The home page of the product links to a privacy policy and an email address, names an icon, and has no terms.
// The product site since the campaign started: 12 referring domains then, 18 after a week, 30 now.
function authorityOf(startedAt: string | null) {
  if (!startedAt) return { site: 'harbor-cafe.example.com', startedAt: null, points: [] };
  const reading = (value: number, readAt: string, run: string) => ({ value, readAt, runId: `00000000-0000-0000-0000-00000000000${run}` });
  const points = [
    { at: '2026-12-01T09:00:00Z', referringDomains: reading(12, '2026-11-08', '1') },
    { at: '2026-12-08T09:00:00Z', referringDomains: reading(18, '2026-12-06', '2') },
    { at: '2026-12-15T09:00:00Z', referringDomains: reading(30, '2026-12-14', '3') },
  ];
  return { site: 'harbor-cafe.example.com', startedAt: '2026-12-01T09:00:00Z', points };
}

function readinessOf() {
  const check = (key: string, state: string, needed: boolean, url: string | null = null) => ({ key, state, needed, url });
  return {
    site: website,
    ready: true,
    readAt: '2026-12-15T09:00:00Z',
    checks: [
      check('siteAnswers', 'met', true, `${website}/`),
      check('secureAddress', 'met', true),
      check('pricingPage', 'missing', false),
      check('privacyPage', 'met', true, `${website}/privacy`),
      check('termsPage', 'missing', false),
      check('contactPage', 'met', true, 'mailto:hello@harbor-cafe.example.com'),
      check('siteIcon', 'met', false, `${website}/icon.png`),
      check('shareImage', 'missing', false),
    ],
  };
}

function summaryOf(entries: readonly Entry[], project: Project) {
  const count = (...states: Entry['state'][]) => entries.filter((entry) => states.includes(entry.state)).length;
  const sentOnce = entries.some((entry) => entry.receipt);
  return {
    prepared: entries.length,
    needsYou: count('needs_you'),
    sending: count('sending'),
    sent: count('sent'),
    accepted: count('accepted'),
    listed: count('listed'),
    open: count('draft', 'approved', 'sending', 'uncertain', 'needs_you', 'sent'),
    closed: count('declined', 'failed', 'skipped', 'withdrawn', 'removed'),
    ownSite: sentOnce
      ? {
          site: project.domain,
          firstSentAt: '2026-12-04T09:00:00Z',
          before: { referringDomains: reading(12, '2026-11-08', 'run-1'), monthlyVisits: null },
          latest: { referringDomains: reading(30, '2026-12-06', 'run-3'), monthlyVisits: null },
        }
      : null,
  };
}

const fits: DestinationRecommendation['eligibility'] = { eligible: true, unknown: [], unmet: [] };

function recommendationsOf(entries: readonly Entry[]): DestinationRecommendation[] {
  const entryFor = (target: DestinationSummary) => {
    const found = entries.find((entry) => entry.destinationId === target.id && !['skipped', 'withdrawn'].includes(entry.state));
    return found ? { id: found.id, state: found.state } : null;
  };
  const recommend = (target: DestinationSummary, score: number, reasons: string[], eligibility = fits): DestinationRecommendation => ({
    destination: target,
    score,
    reasons,
    eligibility,
    blockedBy: [],
    submission: entryFor(target),
    siteMetrics: null,
  });
  const unmet = (reason: string, fact: string, qualifiesOn: string | null) => ({
    eligible: false,
    unknown: [],
    unmet: [{ reason, fact, actual: null, qualifiesOn }],
  });
  return [
    recommend(awesomeMenus, 90, ['Lists APIs for cafes and restaurants.', 'Takes open-source projects.']),
    recommend(menuTools, 80, ['Takes menu tools of every kind.']),
    recommend(apiShelf, 70, ['Takes APIs.', 'Free to list.']),
    recommend(devPicks, 40, ['Takes developer tools.'], unmet('Needs a repository with 200 stars.', 'stars', null)),
    recommend(techWeekly, 30, ['Writes about cafe software.'], unmet('Needs a repository at least two years old.', 'age', '2027-03-14')),
  ];
}

const notFound = (message: string): Answer => ({ status: 404, value: { status: 404, code: 'not_found', message } });
const ok = (value: unknown): Answer => ({ status: 200, value });

function handoffOf(entry: Entry) {
  return {
    submissionId: entry.id,
    state: entry.state,
    destination: entry.destination,
    change: entry.change,
    contentHash: entry.contentHash,
    checklist: entry.change.checklist ?? [],
    plan: terms[entry.destinationId]?.plans.find(({ name }) => name === entry.plan) ?? null,
    steps: ['Open the form of the destination.', 'Fill it from the entry.', 'Record the address of the listing.'],
    manualLink: entry.change.method === 'github-pull-request' ? 'https://github.com/menu-lists/awesome-menus/edit/main/README.md' : null,
  };
}

type FormText = NonNullable<NonNullable<Entry['change']['form']>['fields']>[number];

// API Shelf publishes the lengths of its fields; the other forms publish none.
function formFields(target: DestinationSummary, profile: ProductProfile | undefined): FormText[] | undefined {
  if (target.id !== apiShelf.id || !profile) return undefined;
  return [
    { name: 'tagline', text: profile.summary, max: 60 },
    { name: 'description', text: profile.description, min: 20, max: 160 },
    { name: 'story', min: 50 },
  ];
}

function prepared(state: SubmissionsState, projectId: string, destinationId: string): Answer {
  const target = destinations.find(({ id }) => id === destinationId);
  if (!target) return notFound('There is no such destination in the catalog.');
  state.made += 1;
  const fields = formFields(target, state.profiles[projectId]);
  const entry = entryOf(projectId, `made-${state.made}`, target, 'draft', {
    form: { url: `${target.url}/submit`, ...(fields ? { fields } : {}) },
    summary: state.profiles[projectId]?.summary ?? '',
    checklist: ['Use a square logo of at least 256 pixels.'],
  });
  entry.events = [event(entry, 'prepared', { contentHash: entry.contentHash })];
  state.entries[projectId] = [...(state.entries[projectId] ?? []), entry];
  return { status: 201, value: entry };
}

function moved(entry: Entry, next: Entry['state'], kind: string, detail: Record<string, unknown> = {}): Answer {
  entry.state = next;
  entry.updatedAt = '2026-12-20T09:30:00Z';
  entry.events = [event(entry, kind, detail, entry.updatedAt), ...entry.events];
  return ok(entry);
}

function recorded(entry: Entry, url: string): Answer {
  const onListing = url.startsWith(entry.destination?.url ?? 'none');
  const pull = Number(url.match(/^https:\/\/github\.com\/[^/]+\/[^/]+\/pull\/(\d+)$/)?.[1]);
  entry.receipt = pull ? { kind: 'pull-request', number: pull, url } : { kind: onListing ? 'listing' : 'form', url };
  entry.route = 'manual';
  return moved(entry, 'sent', 'sent');
}

const profileDescriptions = new WeakMap<Entry, string>();

// A description of the entry's own takes the place of the profile's in the form, within the length the form publishes.
function describedAgain(entry: Entry, description: string | null) {
  const field = entry.change.form?.fields?.find(({ name }) => name === 'description');
  if (!field) return;
  if (!profileDescriptions.has(entry)) profileDescriptions.set(entry, field.text ?? '');
  field.text = description ?? profileDescriptions.get(entry);
  const tooLong = (field.text?.length ?? 0) > (field.max ?? Number.POSITIVE_INFINITY);
  const message = `This form takes a description up to ${field.max} characters. Write a shorter description for this destination before approving it.`;
  entry.problems = tooLong ? [{ code: 'entry-too-long', message }] : [];
}

function drafted(entry: Entry, body: { section?: string | null; entry?: string | null; description?: string | null }): Answer {
  if ('section' in body) entry.section = body.section ?? null;
  if ('description' in body) {
    entry.descriptionOverride = body.description ?? null;
    if (body.description) entry.change.description = body.description;
    else delete entry.change.description;
    describedAgain(entry, body.description ?? null);
  }
  if ('entry' in body) {
    entry.entryOverride = body.entry ?? null;
    entry.change.entry = line('Harbor Menu', body.entry ?? 'Read the menu and opening hours of a cafe from any app.');
  }
  entry.contentHash = `${entry.contentHash}+`;
  return moved(entry, 'draft', 'edited', { contentHash: entry.contentHash });
}

const conflict = (message: string): Answer => ({ status: 409, value: { status: 409, code: 'conflict', message } });

/** How often a page read an entry while it was being sent. Pinler forks the list in the background meanwhile. */
const readsWhileSending = new WeakMap<Entry, number>();

function sentFromAccount(state: SubmissionsState, entry: Entry): Answer {
  const login = state.github.login;
  if (!login) return conflict('Connect a GitHub account under Workspace providers before sending.');
  readsWhileSending.set(entry, 0);
  return moved(entry, 'sending', 'send-requested', { login });
}

// The first read after the request still finds the entry sending; the next one finds the pull request open.
function readWhileSending(entry: Entry) {
  const reads = (readsWhileSending.get(entry) ?? 0) + 1;
  readsWhileSending.set(entry, reads);
  if (reads < 2) return;
  entry.receipt = { kind: 'pull-request', number: 7, url: 'https://github.com/menu-lists/awesome-menus/pull/7' };
  entry.route = 'connection';
  moved(entry, 'sent', 'sent');
}

function changeEntry(state: SubmissionsState, entry: Entry, method: string, part: string, body: Record<string, unknown>): Answer | undefined {
  if (method === 'PATCH' && part === '') return drafted(entry, body);
  if (method === 'GET' && part === '' && entry.state === 'sending') readWhileSending(entry);
  if (method !== 'POST') return undefined;
  if (part === 'send') return sentFromAccount(state, entry);
  if (part === 'approve') {
    if (body.contentHash !== entry.contentHash) return { status: 409, value: { status: 409, message: 'The entry changed since you read it.' } };
    entry.approvedHash = entry.contentHash;
    return moved(entry, 'approved', 'approved');
  }
  if (part === 'refresh') return moved(entry, entry.state, 'refreshed', { contentHash: entry.contentHash });
  if (part === 'skip') return moved(entry, 'skipped', 'skipped');
  if (part === 'withdraw') return moved(entry, 'withdrawn', 'withdrawn');
  if (part === 'result') return recorded(entry, String(body.url ?? ''));
  if (part === 'check') {
    entry.lastCheckedAt = '2026-12-20T09:30:00Z';
    const next = entry.receipt?.kind === 'listing' && entry.state === 'sent' ? 'listed' : entry.state;
    return moved(entry, next, 'checked', { from: entry.state, reason: 'shown' });
  }
  return undefined;
}

/** The made-up product links back from its page of partners alone, and that page is down when it is read again: nothing is
 * kept of that, as the server does it. */
function linkedBack(entry: Entry, url: string): Answer {
  if (!url.startsWith(website)) {
    return { status: 400, value: { status: 400, code: 'invalid_input', message: "Give a page of the product's own website, with https." } };
  }
  const last = entry.events.find(({ kind }) => kind === 'link-back');
  if (last?.detail.url === url && last.detail.reason === 'found') {
    return ok({ url, state: 'unreadable', link: null, checkedAt: '2026-12-20T10:30:00Z' });
  }
  const state = url.endsWith('/partners') ? 'found' : 'missing';
  const link = state === 'found' ? { href: entry.destination?.url ?? '', rel: [] } : null;
  entry.events = [event(entry, 'link-back', { url, reason: state, link }, '2026-12-20T09:30:00Z'), ...entry.events];
  return ok({ url, state, link, checkedAt: '2026-12-20T09:30:00Z' });
}

function planned(entry: Entry, plan: string | null): Answer {
  const plans = terms[entry.destinationId]?.plans ?? [];
  if (plan !== null && !plans.some(({ name }) => name === plan)) return conflict(`${entry.destination?.name} has no plan of this name.`);
  entry.plan = plan;
  return moved(entry, entry.state, 'plan', { plan });
}

function answerEntry(state: SubmissionsState, entries: readonly Entry[], method: string, rest: string, body: Record<string, unknown>): Answer {
  const [id = '', part = ''] = rest.split('/');
  const entry = entries.find((one) => one.id === decodeURIComponent(id));
  if (!entry) return notFound('There is no such submission here.');
  const changedEntry = changeEntry(state, entry, method, part, body);
  if (changedEntry) return changedEntry;
  if (part === 'link-back') return linkedBack(entry, typeof body.url === 'string' ? body.url : website);
  if (part === 'plan') return planned(entry, typeof body.plan === 'string' ? body.plan : null);
  if (part === 'handoff') return ok(handoffOf(entry));
  if (part === 'replacements') return ok(recommendationsOf(entries).filter(({ submission }) => !submission).slice(0, 1));
  if (part === 'summary-suggestion') return written(entry, String(body.writerId));
  return ok(entry);
}

/** What a writing model proposes: the summary, and the line of the list that carries it. Nothing of the entry changes. */
function written(entry: Entry, writerId: string): Answer {
  const summary = 'Serve the menu and hours of a cafe as JSON.';
  const line = `[Harbor Menu](https://github.com/harbor-example/harbor-menu) - ${summary}`;
  const suggestion: SubmissionSummarySuggestion = {
    writerId,
    summary,
    entry: entry.change.entry === null ? summary : line,
    maxLength: 120,
    model: 'made-up-1',
    inputTokens: 412,
    outputTokens: 14,
  };
  return ok(suggestion);
}

function answerProfile(state: SubmissionsState, project: Project, method: string, part: string, body: unknown): Answer {
  const saved = state.profiles[project.id];
  if (method === 'PUT') {
    const input = body as ProductProfileInput;
    const revision = (saved?.revision ?? 0) + 1;
    const profile: ProductProfile = {
      ...input,
      categories: input.categories ?? [],
      projectId: project.id,
      revision,
      facts: saved?.facts ?? null,
      factsReadAt: saved?.factsReadAt ?? null,
      createdAt: saved?.createdAt ?? changed,
      updatedAt: '2026-12-20T09:30:00Z',
    };
    state.profiles[project.id] = profile;
    return ok(profile);
  }
  if (!saved) return notFound('This project has no product profile yet.');
  if (part === '/facts') {
    saved.factsReadAt = '2026-12-20T09:30:00Z';
    if (saved.facts) saved.facts.stars = 131;
  }
  return ok(saved);
}

type Campaign = SubmissionCampaign;
type Target = CampaignTarget;

const noCampaign: Campaign = { campaign: null, pace: null, due: [], targets: [] };

/** What an approved target needs next, from the entry it has. */
function nextOf(target: Pick<Target, 'state' | 'submission'>): Target['next'] {
  if (target.state !== 'approved') return null;
  if (!target.submission) return 'prepare';
  if (target.submission.state === 'draft') return 'approve';
  if (target.submission.state === 'approved') return 'send';
  return null;
}

function withDue(view: Campaign, entries: readonly Entry[]): Campaign {
  if (!view.campaign || !view.pace) return view;
  const targets = view.targets.map((target) => {
    const found = entries.find((entry) => entry.destinationId === target.destinationId && !['skipped', 'withdrawn'].includes(entry.state));
    const submission = found ? { id: found.id, state: found.state } : null;
    return { ...target, submission, next: nextOf({ state: target.state, submission }) };
  });
  const due = view.campaign.paused ? [] : targets.filter((target) => target.next !== null).slice(0, view.pace.remaining);
  return { ...view, targets, due };
}

function savedCampaign(state: SubmissionsState, projectId: string, body: SubmissionCampaignInput): Campaign {
  const before = state.campaigns[projectId] ?? noCampaign;
  const size = body.size ?? 25;
  const kept = before.targets.filter((target) => target.state !== 'proposed');
  const ranked = recommendationsOf(state.entries[projectId] ?? []).map((item) => item.destination);
  const proposed = ranked
    .filter((target) => !kept.some((found) => found.destinationId === target.id))
    .slice(0, Math.max(0, size - kept.length))
    .map((target, index): Target => ({
      destinationId: target.id,
      destination: target,
      state: 'proposed',
      position: index + 1,
      decidedAt: null,
      submission: null,
      next: null,
    }));
  const settings = {
    goal: body.goal ?? 'fit',
    size,
    paceCount: body.paceCount,
    pacePer: body.pacePer,
    paused: body.paused ?? false,
    createdAt: before.campaign?.createdAt ?? changed,
    updatedAt: changed,
  };
  const pace = { count: body.paceCount, per: body.pacePer, sent: 0, remaining: body.paceCount };
  return { campaign: settings, pace, due: [], targets: [...kept, ...proposed] };
}

function decided(view: Campaign, destinationId: string, decision: 'approve' | 'drop'): Campaign {
  const state: Target['state'] = decision === 'approve' ? 'approved' : 'dropped';
  const targets = view.targets.map((target) => (target.destinationId === destinationId ? { ...target, state, decidedAt: changed } : target));
  return { ...view, targets };
}

type CampaignBrief = { goal: string; size: number; paceCount: number; pacePer: string; paused: boolean; proposed: number; approved: number; dropped: number };

function briefOf(view: Campaign | undefined): CampaignBrief | null {
  if (!view?.campaign) return null;
  const count = (state: Target['state']) => view.targets.filter((target) => target.state === state).length;
  const { goal, size, paceCount, pacePer, paused } = view.campaign;
  return { goal, size, paceCount, pacePer, paused, proposed: count('proposed'), approved: count('approved'), dropped: count('dropped') };
}

/** One report for all the projects: each one's entries by stage and its campaign in brief. */
export function answerSubmissionsOverview(state: SubmissionsState, projects: readonly Project[]): Answer {
  const lines = projects.map((project) => {
    const { ownSite: _ownSite, ...entries } = summaryOf(state.entries[project.id] ?? [], project);
    return { projectId: project.id, name: project.name, domain: project.domain, entries, campaign: briefOf(state.campaigns[project.id]) };
  });
  return ok(lines);
}

const refusedInput = (message: string): Answer => ({ status: 400, value: { status: 400, code: 'invalid_input', message } });

/** The campaign copied to other projects: its settings and its drops, with proposals from each project's own ranking. */
function copiedCampaign(state: SubmissionsState, projects: readonly Project[], view: Campaign, body: Record<string, unknown>): Answer {
  if (!view.campaign) return notFound('This product has no submission plan yet. Save one first.');
  const asked = Array.isArray(body.projectIds) ? body.projectIds.map(String) : [];
  if (asked.length === 0) return refusedInput('Name at least one project to copy the plan to.');
  for (const other of asked) {
    if (!projects.some(({ id }) => id === other)) return notFound('Project was not found.');
    if (!state.profiles[other]) return notFound('This project has no product profile yet.');
  }
  const { goal, size, paceCount, pacePer, paused } = view.campaign;
  const drops = view.targets.filter((target) => target.state === 'dropped');
  const copies = asked.map((other) => {
    const before = state.campaigns[other] ?? noCampaign;
    const known = new Set(before.targets.map((target) => target.destinationId));
    const carried = drops.filter((target) => !known.has(target.destinationId)).map((target) => ({ ...target, submission: null, next: null }));
    state.campaigns[other] = { ...before, targets: [...before.targets, ...carried] };
    const saved = savedCampaign(state, other, { goal, size, paceCount, pacePer, paused });
    state.campaigns[other] = saved;
    const proposed = saved.targets.filter((target) => target.state === 'proposed').length;
    return { projectId: other, proposed, dropped: carried.length };
  });
  return ok({ copies });
}

function answerCampaign(
  state: SubmissionsState,
  projects: readonly Project[],
  projectId: string,
  method: string,
  part: string,
  body: Record<string, unknown>,
): Answer {
  const entries = state.entries[projectId] ?? [];
  const keep = (view: Campaign) => {
    state.campaigns[projectId] = view;
    return ok(withDue(view, entries));
  };
  const view = state.campaigns[projectId] ?? noCampaign;
  if (part === '' && method === 'GET') return ok(withDue(view, entries));
  if (part === '' && method === 'PUT') return keep(savedCampaign(state, projectId, body as unknown as SubmissionCampaignInput));
  if (part === '/targets') return keep(decided(view, String(body.destinationId), body.decision === 'drop' ? 'drop' : 'approve'));
  if (part === '/copies' && method === 'POST') return copiedCampaign(state, projects, view, body);
  if (part === '/approve-all') {
    return keep({ ...view, targets: view.targets.map((target) => (target.state === 'proposed' ? { ...target, state: 'approved' as const, decidedAt: changed } : target)) });
  }
  return notFound('There is no such campaign route.');
}

// The report of every entry, as the server writes one line of it.
function reportLineOf(entry: Entry): SubmissionReportLine {
  const linked = entry.events.find((event) => event.kind === 'linked')?.detail as
    | { link?: { href: string; rel: string[] }; indexable?: boolean }
    | undefined;
  const found = linked?.link;
  const link = found ? { found: true, href: found.href, rel: found.rel, followed: !found.rel.includes('nofollow') } : null;
  return {
    submissionId: entry.id,
    destinationId: entry.destinationId,
    destination: entry.destination?.name ?? null,
    destinationKind: entry.destination?.kind ?? null,
    method: entry.destination?.method ?? null,
    state: entry.state,
    route: entry.route ?? null,
    address: entry.receipt?.url ?? null,
    preparedAt: entry.createdAt,
    sentAt: entry.events.find((event) => event.kind === 'sent')?.createdAt ?? null,
    stateSince: entry.updatedAt,
    lastCheckedAt: entry.lastCheckedAt ?? null,
    link: linked ? (link ?? { found: false, href: null, rel: [], followed: false }) : null,
    indexable: linked?.indexable ?? null,
  };
}

function pageOf<Item>(items: readonly Item[], url: URL) {
  const offset = Number(url.searchParams.get('offset') ?? 0);
  const limit = Number(url.searchParams.get('limit') ?? 100);
  return items.slice(offset, offset + limit);
}

/** Every link handed out, with the state and the project it opens, since a shared page sends no cookie to find them. */
const links = new Map<string, { state: SubmissionsState; project: Project }>();

function tokenOf(made: number) {
  return `pssr_${`link${made}`.padEnd(43, 'x')}`;
}

function shareOf(state: SubmissionsState, projectId: string): SubmissionReportShare {
  const live = state.shares[projectId];
  return { shared: Boolean(live), expiresAt: live?.expiresAt ?? null };
}

function answerShare(state: SubmissionsState, projectId: string, method: string, body: Record<string, unknown>): Answer {
  const live = state.shares[projectId];
  if (method !== 'GET' && live) links.delete(live.token);
  if (method === 'DELETE') delete state.shares[projectId];
  if (method !== 'POST') return ok(shareOf(state, projectId));
  state.made += 1;
  const hours = Number(body.hours ?? 168);
  const issued = { token: tokenOf(state.made), expiresAt: new Date(Date.parse(changed) + hours * 3600 * 1000).toISOString() };
  state.shares[projectId] = issued;
  return ok(issued);
}

/** Every badge turned on and not replaced or turned off since, which a README loads without a session. */
const liveBadges = new Set<string>();

function answerBadge(state: SubmissionsState, projectId: string, method: string): Answer {
  const live = state.badges[projectId];
  if (method !== 'GET' && live) liveBadges.delete(live.badgeId);
  if (method === 'DELETE') delete state.badges[projectId];
  if (method === 'POST') {
    state.made += 1;
    const badgeId = `plb_${`badge${state.made}`.padEnd(22, 'b')}`;
    state.badges[projectId] = { badgeId, createdAt: changed };
    liveBadges.add(badgeId);
  }
  const shown = state.badges[projectId];
  return ok({ enabled: Boolean(shown), badgeId: shown?.badgeId ?? null, createdAt: shown?.createdAt ?? null });
}

const badgeImagePath = /^\/listed\/(plb_[A-Za-z0-9_-]{22})\/badge\.svg$/;

export const isBadgeImageAddress = (path: string) => badgeImagePath.test(path);

/** The image of a live badge, as the server draws it for a README; a badge that is off is not found. */
export function badgeImageOf(path: string): string | undefined {
  const badgeId = badgeImagePath.exec(path)?.[1];
  if (!badgeId || !liveBadges.has(badgeId)) return undefined;
  return (
    '<svg xmlns="http://www.w3.org/2000/svg" width="88" height="20" role="img" aria-label="Listed on 1 site">' +
    '<title>Listed on 1 site</title><rect width="88" height="20" fill="#2453c7"/></svg>'
  );
}

export const isProposalsAddress = (path: string) => /^\/api\/v1\/destination-proposals(\/[^/]+)?$/.test(path);

/** The proposals of the workspace: kept once each, and refused for what the catalog has. */
export function answerProposals(state: SubmissionsState, method: string, path: string, body: unknown): Answer {
  if (method === 'GET') return ok(state.proposals);
  if (method === 'DELETE') {
    const id = path.split('/').at(-1);
    if (!state.proposals.some((one) => one.id === id)) return notFound('This proposal does not exist in the workspace.');
    state.proposals = state.proposals.filter((one) => one.id !== id);
    return ok(state.proposals);
  }
  const asked = (body ?? {}) as { url?: string; takes?: string; rulesUrl?: string };
  const address = new URL(asked.url ?? 'https://nothing.example.com');
  const isList = address.host === 'github.com';
  const key = (isList ? address.pathname.slice(1) : address.host.replace(/^www\./, '')).toLowerCase();
  const held = destinations.find((one) => one.url.toLowerCase().includes(key));
  if (held) return conflict(`The catalog has ${held.name} already.`);
  if (state.proposals.some((one) => one.key === key)) return conflict(`This workspace proposed ${key} already.`);
  state.made += 1;
  const proposal: DestinationProposal = {
    id: `proposal-${state.made}`,
    kind: isList ? 'list' : 'site',
    key,
    url: address.href,
    takes: asked.takes || null,
    rulesUrl: asked.rulesUrl || null,
    proposedAt: changed,
    destination: null,
  };
  state.proposals = [proposal, ...state.proposals];
  return ok(state.proposals);
}

export const isGitHubConnectionAddress = (path: string) => path === '/api/v1/github-connection';

/** The GitHub account of the workspace. Only an owner connects or forgets it; GitHub names the account of the token. */
export function answerGitHubConnection(state: SubmissionsState, method: string, body: unknown, isOwner: boolean): Answer {
  if (method === 'GET') return ok(state.github);
  if (!isOwner) {
    const message = 'Only an owner of this workspace can change its connections and keys.';
    return { status: 403, value: { status: 403, code: 'forbidden', message } };
  }
  if (method === 'DELETE') {
    state.github = { ...state.github, connected: false, login: null, connectedAt: null };
    return ok(state.github);
  }
  const token = String((body as { token?: unknown } | undefined)?.token ?? '');
  if (!/^[A-Za-z0-9_]{20,255}$/.test(token)) {
    const message = 'Paste the token exactly as GitHub shows it.';
    return { status: 400, value: { status: 400, code: 'invalid_input', message } };
  }
  state.github = { ...state.github, connected: true, login: 'harbor-bot', connectedAt: changed };
  return ok(state.github);
}

const sharedPath = /^\/api\/v1\/shared\/submission-reports\/([^/]+)$/;

export const isSharedReportAddress = (path: string) => sharedPath.test(path);

/** The report a shared link opens: found by its token alone, as the server finds it. */
export function answerSharedReport(authorization: string | undefined, url: URL): Answer {
  const projectId = sharedPath.exec(url.pathname)?.[1];
  const token = /^Bearer (pssr_[A-Za-z0-9_-]{43})$/.exec(authorization ?? '')?.[1];
  const opened = token ? links.get(token) : undefined;
  if (!opened || opened.project.id !== projectId) return notFound('Shared report is unavailable.');
  const { state, project } = opened;
  const profile = state.profiles[project.id];
  const entries = state.entries[project.id] ?? [];
  const report: SharedSubmissionReport = {
    product: { name: profile?.name ?? project.name, summary: profile?.summary ?? '', kind: profile?.kind ?? 'other' },
    entries: pageOf(entries.map(reportLineOf), url),
    ownSite: summaryOf(entries, project).ownSite,
    expiresAt: state.shares[project.id]?.expiresAt ?? changed,
  };
  return ok(report);
}

const projectPath =
  /^\/api\/v1\/projects\/([^/]+)\/(profile|submissions|submission-campaign|destination-recommendations|destination-candidates|press-releases|local-listings|journalists)(\/.*)?$/;

const lookupPath = '/api/v1/destinations/lookup';

export const isSubmissionsAddress = (path: string) => path === lookupPath || projectPath.test(path);

function lookedUp(id: string | null): Answer {
  const target = destinations.find((one) => one.id === id);
  if (!target) return notFound('Destination was not found.');
  return ok({ ...target, terms: terms[target.id] ?? unread, playbook: {} });
}

export function answerSubmissions(state: SubmissionsState, projects: readonly Project[], method: string, url: URL, body: unknown): Answer {
  if (url.pathname === lookupPath) return lookedUp(url.searchParams.get('id'));
  const [, projectId, area = '', part = ''] = projectPath.exec(url.pathname) ?? [];
  const project = projects.find(({ id }) => id === projectId);
  if (!project) return notFound('There is no such project here.');
  if (area === 'profile') return answerProfile(state, project, method, part, body);
  if (area === 'press-releases') {
    const releases = (state.press[project.id] ??= []);
    const made = () => `release-${(state.made += 1)}`;
    const pickupsOf = (release: string) => (state.pickups[release] ??= []);
    return answerPress(releases, made, state.profiles[project.id]?.description ?? '', method, part, url, body, pickupsOf);
  }
  if (area === 'journalists') return answerJournalists(method, body);
  if (area === 'local-listings') {
    const local = (state.local[project.id] ??= { business: null, listings: [] });
    return answerLocal(local, method, part, body, () => `listing-${(state.made += 1)}`);
  }
  if (area === 'submission-campaign') return answerCampaign(state, projects, project.id, method, part, (body ?? {}) as Record<string, unknown>);
  const entries = state.entries[project.id] ?? [];
  if (area === 'destination-recommendations') return ok(recommendationsOf(entries));
  if (area === 'destination-candidates' && part === '/found') return ok(foundOf(entries));
  if (area === 'destination-candidates' && part === '/lists') {
    const linkedFrom = [{ id: awesomeMenus.id, name: awesomeMenus.name }];
    return ok(entries.length ? [{ repository: 'menu-lists/awesome-coffee', url: 'https://github.com/menu-lists/awesome-coffee', linkedFrom }] : []);
  }
  if (area === 'destination-candidates') {
    return ok([
      { site: 'menus.example.com', citations: 4 },
      { site: 'cafe-guide.example.com', citations: 1 },
    ]);
  }
  if (part === '/summary') return ok(summaryOf(entries, project));
  if (part === '/readiness') return ok(readinessOf());
  if (part === '/campaign/authority') return ok(authorityOf(state.campaigns[project.id]?.campaign?.createdAt ?? null));
  if (part === '/report') return ok(pageOf(entries.map(reportLineOf), url));
  if (part === '/badge') return answerBadge(state, project.id, method);
  if (part === '/report/share') {
    const answer = answerShare(state, project.id, method, (body ?? {}) as Record<string, unknown>);
    const live = state.shares[project.id];
    if (live) links.set(live.token, { state, project });
    return answer;
  }
  if (part === '' && method === 'POST') return prepared(state, project.id, String((body as { destinationId?: string }).destinationId));
  if (part === '') {
    const offset = Number(url.searchParams.get('offset') ?? 0);
    const limit = Number(url.searchParams.get('limit') ?? 100);
    return ok(entries.slice(offset, offset + limit).map(({ events: _events, ...entry }) => entry));
  }
  return answerEntry(state, entries, method, part.slice(1), (body ?? {}) as Record<string, unknown>);
}
