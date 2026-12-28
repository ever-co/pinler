// SPDX-License-Identifier: Apache-2.0
// Serves the built app and answers its calls from the types of the client, until the real server does. A browser names
// its scene in the cookie `stand_in`, as `<scene>.<anything>`, and has a state of its own.
// The files come from a folder, or from the real server when its address is given instead: then every test runs under
// the headers of that server.
import { randomUUID } from 'node:crypto';
import { createReadStream, existsSync, statSync } from 'node:fs';
import { createServer, get, type IncomingMessage, type ServerResponse } from 'node:http';
import { extname, join, normalize } from 'node:path';
import { gzipSync } from 'node:zlib';
import { answerAgency, answerSharedAgency, isAgencyAddress, isSharedAgencyAddress } from './agency.ts';
import type { Chosen } from '@ever-pinler/kit-table';
import type { WorkspaceRole } from '@ever-pinler/runtime-web-client';
import type { PeopleQuestion } from '../../src/gallery/people-calls.ts';
import { answerAudits, isAuditsAddress } from './audits.ts';
import { answerChat, isChatAddress, panelInCookies } from './chat.ts';
import { answerConnections, isConnectionsAddress } from './connections.ts';
import { answerContent, endWriting, isContentAddress } from './content.ts';
import { answerIdentity, isIdentityAddress } from './identity.ts';
import { answerPeople, answerPeopleRun } from './long-list.ts';
import { answerMentions, captureAnswer, isMentionsAddress } from './mentions.ts';
import { answerOverview, isOverviewAddress } from './overview.ts';
import { answerOwnership, isOwnershipAddress } from './ownership.ts';
import { readPages, statusOf } from './pages.ts';
import { answerInvitation, answerTeam, ines, isInvitationAddress, isTeamAddress } from './people.ts';
import { answerPlatform, switchIn } from './platform.ts';
import { once } from './research-state.ts';
import { answerResearch, isResearchAddress } from './research.ts';
import { answerReport, isReportAddress } from './reports.ts';
import { answerSavedViews, isSavedViewAddress } from './saved-views.ts';
import { answerSiteData, isSiteDataAddress } from './site-data.ts';
import { answerAlerts, isAlertsAddress } from './alerts.ts';
import { createState, type State } from './state.ts';
import {
  answerGitHubConnection,
  answerProposals,
  answerSharedReport,
  answerSubmissions,
  answerSubmissionsOverview,
  badgeImageOf,
  isBadgeImageAddress,
  isGitHubConnectionAddress,
  isProposalsAddress,
  isSharedReportAddress,
  isSubmissionsAddress,
} from './submissions.ts';
import { answerNewsSearch } from './press-journalists.ts';
import { answerToolbox, isToolboxAddress } from './toolbox.ts';
import { answerVisibility, isVisibilityAddress } from './visibility.ts';

const [files = 'dist-fixture', port = '24411'] = process.argv.slice(2);
const pages = await readPages(files);
const states = new Map<string, State>();

const types: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
};

function stateFor(request: IncomingMessage): State {
  const name = /(?:^|;\s*)stand_in=([\w.-]+)/.exec(request.headers.cookie ?? '')?.[1] ?? 'key';
  const known = states.get(name);
  if (known) return known;
  const state = createState(name.split('.')[0] ?? '');
  states.set(name, state);
  return state;
}

async function readText(message: IncomingMessage): Promise<string> {
  const parts: Buffer[] = [];
  for await (const part of message) parts.push(part as Buffer);
  return Buffer.concat(parts).toString();
}

async function readBody<Body = Record<string, string>>(request: IncomingMessage): Promise<Body> {
  return JSON.parse((await readText(request)) || '{}');
}

function answer(response: ServerResponse, status: number, value?: unknown) {
  response.writeHead(status, { 'Content-Type': 'application/json', 'Cache-Control': 'no-store' });
  response.end(value === undefined ? undefined : JSON.stringify(value));
}

const refuse = (response: ServerResponse, status: number, message: string) => answer(response, status, { message });

/** The answer the server gives for a module that is off, word for word. */
function refuseModule(response: ServerResponse, module: string) {
  const message = 'This module is switched off here. An owner can switch it on in Settings.';
  answer(response, 403, { status: 403, code: 'module_off', message, module });
}

/** The workspace this browser works in, whichever tab chose it. */
const chosenIn = (state: State) => state.workspaces?.current ?? 'user:own';

/** Whether a page of this browser was opened in another workspace than the one it would reach now. */
function isOfAnotherWorkspace(request: IncomingMessage, pathname: string): boolean {
  const openedIn = request.headers['x-pinler-page-workspace'];
  if (!openedIn || !pathname.startsWith('/api/v1/')) return false;
  const state = stateFor(request);
  return state.boot.session !== 'none' && openedIn !== chosenIn(state);
}

function refusePage(response: ServerResponse) {
  const message = 'This browser works in another workspace now. Load the page again.';
  answer(response, 409, { status: 409, code: 'workspace_changed', message });
}

const answersFor = (state: State, module: string) =>
  state.boot.modules.includes(module) && !state.refusing?.includes(module);

type Handler = (state: State, request: IncomingMessage, response: ServerResponse, url: URL) => unknown;

/** The source archive the boot document offers. Its content is made up. */
const sourceArchive = gzipSync('The source of the stand-in.');

const handlers: Record<string, Handler> = {
  'GET /api/boot': (state, request, response) => {
    const workspace = state.boot.session === 'none' ? {} : { workspace: chosenIn(state) };
    answer(response, 200, { ...state.boot, ...workspace, panel: panelInCookies(request.headers.cookie) });
  },
  // One report for all the projects, beside the addresses of one project.
  'GET /api/v1/submissions/overview': (state, _request, response) => {
    if (!answersFor(state, 'submissions')) return refuseModule(response, 'submissions');
    const found = answerSubmissionsOverview(state.submissions, state.projects);
    answer(response, found.status, found.value);
  },
  // The news search of the press page, apart from the made-up jobs of the toolbox, so their lists stay as they are.
  'POST /api/v1/toolbox/jobs/search.news/runs': async (_state, request, response) => {
    const found = answerNewsSearch(await readBody<unknown>(request));
    answer(response, found.status, found.value);
  },
  'POST /api/session': (state, _request, response) => {
    state.boot.session = 'key';
    answer(response, 200, {});
  },
  'DELETE /api/session': (state, _request, response) => {
    state.boot.session = 'none';
    delete state.boot.demo;
    delete state.projectsFail;
    return answer(response, 200, { url: '/' });
  },
  'GET /source/ever-pinler-source.tar.gz': (state, _request, response) => {
    if (!state.boot.sourceOffer) return refuse(response, 404, 'Not found.');
    response.writeHead(200, { 'Content-Type': 'application/gzip' }).end(sourceArchive);
  },
  'GET /api/v1/projects': (state, _request, response, url) => {
    if (state.projectsFail) return refuse(response, state.projectsFail.status, state.projectsFail.message);
    const offset = Number(url.searchParams.get('offset'));
    const limit = Number(url.searchParams.get('limit'));
    return answer(response, 200, state.projects.slice(offset, offset + limit));
  },
  'POST /api/v1/projects': async (state, request, response) => {
    const { name = '', domain = '', market = '', language = '' } = await readBody(request);
    if (!domain.includes('.')) return refuse(response, 422, 'Enter the domain of a site.');
    const project = { id: domain.replaceAll('.', '-'), name, domain, market, language };
    // The newest project stands first in the list of the server.
    state.projects.unshift(project);
    return answer(response, 201, project);
  },
  // The one-time address. It signs in once, and later it only opens the app.
  'GET /launch': (state, _request, response) => {
    if (!state.launchIsUsed) state.boot = { ...state.boot, session: 'local', member: { role: 'owner' } };
    state.launchIsUsed = true;
    response.writeHead(303, { Location: '/' }).end();
  },
  // For tests only: switches modules, as an owner in another window does.
  'PUT /stand-in/modules': async (state, request, response) => {
    const { off, on } = await readBody(request);
    if (off) switchIn(state.boot, off, false);
    if (on) switchIn(state.boot, on, true);
    return answer(response, 200, {});
  },
  // For tests only: records an answer with the pages it cites, as a finished run does.
  'POST /stand-in/answers': async (state, request, response) => {
    captureAnswer(state.mentions, await readBody<{ project: string; prompt: string; citations: string[] }>(request));
    return answer(response, 200, {});
  },
  // For tests only: the articles that are being written are done, as the worker finishes them.
  'POST /stand-in/written': async (state, request, response) => {
    const { project = '', failed } = await readBody<{ project?: string; failed?: boolean }>(request);
    endWriting(state.content, project, failed === true);
    return answer(response, 200, {});
  },
  // For the gallery only: the hundred thousand people of the long table, and the action on many of them.
  'POST /stand-in/people': async (_state, request, response) => {
    return answer(response, 200, answerPeople(await readBody<PeopleQuestion>(request)));
  },
  'POST /stand-in/people/run': async (state, request, response, url) => {
    const { chosen } = await readBody<{ chosen?: Chosen }>(request);
    return answer(response, 200, answerPeopleRun(state, url.searchParams.get('step') ?? '', chosen));
  },
  'GET /api/v1/words': (state, _request, response) => {
    if (!answersFor(state, 'words')) return refuseModule(response, 'words');
    return answer(response, 200, state.words);
  },
  'POST /api/v1/words': async (state, request, response) => {
    if (!answersFor(state, 'words')) return refuseModule(response, 'words');
    const { text = '' } = await readBody(request);
    const word = { id: randomUUID(), text, length: null, state: 'new' } as const;
    state.words.push(word);
    return answer(response, 201, word);
  },
  'GET /api/workspace': (state, _request, response) => {
    const alone = { userId: 'ines', current: ines.tenant, cleared: false, workspaces: [ines] };
    answer(response, 200, state.workspaces ?? alone);
  },
  'POST /api/workspace': async (state, request, response) => {
    const { tenant = '' } = await readBody(request);
    if (state.workspaceFails) return refuse(response, 403, 'You are not in that workspace any more.');
    if (state.workspaces) state.workspaces.current = tenant;
    return answer(response, 200, {});
  },
};

function serveFile(request: IncomingMessage, response: ServerResponse, pathname: string) {
  const wanted = join(files, normalize(decodeURIComponent(pathname)));
  const isFile = existsSync(wanted) && statSync(wanted).isFile();
  const path = isFile ? wanted : join(files, 'index.html');
  const status = isFile ? 200 : statusOf(pathname, pages, stateFor(request).boot);
  response.writeHead(status, { 'Content-Type': types[extname(path)] ?? 'application/octet-stream' });
  createReadStream(path).pipe(response);
}

const bootDocument = /(<script[^>]* id="pinler-boot"[^>]*>).*?(<\/script>)/s;

/**
 * Hands on the answer of the real server. Its boot document knows no scene, so the page is made to ask for one, and the
 * scene decides whether the address is a page.
 */
function passOn(request: IncomingMessage, response: ServerResponse, pathname: string) {
  const headers = { ...request.headers, 'accept-encoding': 'identity' };
  const onward = get(new URL(request.url ?? '/', files), { headers }, async (answer) => {
    const status = answer.statusCode ?? 502;
    if (!answer.headers['content-type']?.startsWith('text/html')) {
      response.writeHead(status, answer.headers);
      answer.pipe(response);
      return;
    }
    const page = await readText(answer);
    const { 'content-length': _ofTheOldPage, ...kept } = answer.headers;
    const pageStatus = status === 200 ? statusOf(pathname, pages, stateFor(request).boot) : status;
    response.writeHead(pageStatus, kept).end(page.replace(bootDocument, '$1null$2'));
  });
  onward.on('error', (cause) => refuse(response, 502, `${files} does not answer: ${cause.message}`));
}

const platformPath = '/api/v1/platform/';

const sharedPath = '/api/fixture/shared/';

/** The page of a shared link: it answers the token of the header, and needs no session or cookie. */
function serveShared(request: IncomingMessage, response: ServerResponse, pathname: string) {
  const token = /^Bearer (share_[a-z0-9]{8})$/.exec(request.headers.authorization ?? '')?.[1];
  if (!token) return refuse(response, 401, 'This link is not complete.');
  const id = pathname.slice(sharedPath.length);
  // What reached the server beside the token, for the tests: the browser may report headers it did not send.
  const received = { cookie: request.headers.cookie !== undefined, referrer: request.headers.referer !== undefined };
  return answer(response, 200, { title: `Page ${id}, opened with ${token.slice(-4)}`, received });
}

async function serveIdentity(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  const body = request.method === 'POST' ? await readBody<Record<string, unknown>>(request) : {};
  const found = answerIdentity(state.identity, state.boot, request.method ?? 'GET', url.pathname, body);
  answer(response, found.status, found.value);
}

async function serveInvitation(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  const found = answerInvitation(state, url.pathname, await readBody<{ token?: string }>(request));
  answer(response, found.status, found.value);
}

async function serveTeam(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  const body = await readBody<{ role?: WorkspaceRole }>(request);
  const found = answerTeam(state, request.method ?? 'GET', url.pathname, body);
  answer(response, found.status, found.value);
}

async function servePlatform(request: IncomingMessage, response: ServerResponse, pathname: string) {
  const body = await readBody<unknown>(request);
  const path = pathname.slice(platformPath.length);
  const { status, value } = answerPlatform(stateFor(request), request.method ?? 'GET', path, body);
  answer(response, status, value);
}

function serveOverview(state: State, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'overview')) return refuseModule(response, 'overview');
  const found = answerOverview(state.projects, url);
  if (found) answer(response, found.status, found.value);
}

function serveOwnership(state: State, request: IncomingMessage, response: ServerResponse, pathname: string) {
  const found = answerOwnership(state.ownership, state.boot, state.projects, request.method ?? 'GET', pathname);
  answer(response, found.status, found.value);
}

async function serveAudits(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'audits')) return refuseModule(response, 'audits');
  const body = request.method === 'POST' ? await readBody<unknown>(request) : undefined;
  const found = answerAudits(state.audits, state.projects, request.method ?? 'GET', url, body);
  if (found) answer(response, found.status, found.value);
}

async function serveSiteData(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'site-data')) return refuseModule(response, 'site-data');
  const body = ['PUT', 'POST'].includes(request.method ?? '') ? await readBody<unknown>(request) : undefined;
  const found = answerSiteData(state.siteData, state.projects, request.method ?? 'GET', url, body);
  if (found) answer(response, found.status, found.value);
}

async function serveConnections(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'connections')) return refuseModule(response, 'connections');
  const body = ['PATCH', 'POST'].includes(request.method ?? '') ? await readBody<unknown>(request) : undefined;
  const isOwner = state.boot.session !== 'account' || state.boot.member?.role === 'owner';
  const found = answerConnections(state.connections, request.method ?? 'GET', url.pathname, body, isOwner);
  answer(response, found.status, found.value);
}

async function serveContent(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'content')) return refuseModule(response, 'content');
  const body = request.method === 'GET' ? undefined : await readBody<unknown>(request);
  const isViewer = state.boot.member?.role === 'viewer';
  const key = request.headers['idempotency-key'];
  const found = answerContent(state.content, request.method ?? 'GET', url, body, isViewer, typeof key === 'string' ? key : undefined);
  if (!found.policy) return answer(response, found.status, found.value);
  response.writeHead(found.status, { 'Content-Type': 'text/html; charset=utf-8', 'Content-Security-Policy': found.policy });
  response.end(found.value);
}

async function serveMentions(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'mentions')) return refuseModule(response, 'mentions');
  const body = request.method === 'GET' ? undefined : await readBody<unknown>(request);
  const providers = state.connections.providers.map(({ provider }) => provider);
  const isViewer = state.boot.member?.role === 'viewer';
  const productOf = (project: string) => state.submissions.profiles[project]?.name;
  const found = answerMentions(state.mentions, { providers, isViewer, productOf }, request.method ?? 'GET', url, body);
  answer(response, found.status, found.value);
}

async function serveSubmissions(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'submissions')) return refuseModule(response, 'submissions');
  const body = request.method === 'GET' ? undefined : await readBody<unknown>(request);
  const found = answerSubmissions(state.submissions, state.projects, request.method ?? 'GET', url, body);
  answer(response, found.status, found.value);
}

async function serveGitHubConnection(state: State, request: IncomingMessage, response: ServerResponse) {
  if (!answersFor(state, 'submissions')) return refuseModule(response, 'submissions');
  const body = request.method === 'GET' ? undefined : await readBody<unknown>(request);
  const isOwner = state.boot.session !== 'account' || state.boot.member?.role === 'owner';
  const found = answerGitHubConnection(state.submissions, request.method ?? 'GET', body, isOwner);
  answer(response, found.status, found.value);
}

async function serveProposals(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'submissions')) return refuseModule(response, 'submissions');
  const body = request.method === 'POST' ? await readBody<unknown>(request) : undefined;
  const found = answerProposals(state.submissions, request.method ?? 'GET', url.pathname, body);
  answer(response, found.status, found.value);
}

/** The image a README loads from the server itself, outside the app. */
function serveBadgeImage(response: ServerResponse, url: URL) {
  const image = badgeImageOf(url.pathname);
  if (!image) {
    answer(response, 404, { status: 404, code: 'not_found', message: 'Listing badge is unavailable.' });
    return;
  }
  response.writeHead(200, { 'content-type': 'image/svg+xml; charset=utf-8' });
  response.end(image);
}

function serveSharedAgency(request: IncomingMessage, response: ServerResponse, url: URL) {
  const found = answerSharedAgency(request.headers.authorization, url);
  answer(response, found.status, found.value);
}

/** A report opened by a shared link: its token is the only credential, and no cookie finds it. */
function serveSharedReport(request: IncomingMessage, response: ServerResponse, url: URL) {
  const found = answerSharedReport(request.headers.authorization, url);
  answer(response, found.status, found.value);
}

async function serveAlerts(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'alerts')) return refuseModule(response, 'alerts');
  const body = request.method === 'GET' ? undefined : await readBody<unknown>(request);
  const projects = state.projects.map((project) => project.id);
  const found = answerAlerts(state.alerts, projects, request.method ?? 'GET', url, body);
  answer(response, found.status, found.value);
}

/** The month of the workspace: 15 metered runs, some of them of several units, under a limit of 100. */
function serveUsage(state: State, response: ServerResponse) {
  if (!answersFor(state, 'usage')) return refuseModule(response, 'usage');
  answer(response, 200, { month: '2026-12', meteredRuns: 15, reservedUnits: 42, limit: 100, remaining: 58 });
}

async function serveResearch(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'research')) return refuseModule(response, 'research');
  const body = request.method === 'GET' ? undefined : await readBody<unknown>(request);
  const providers = state.connections.providers.map(({ provider }) => provider);
  const key = request.headers['idempotency-key']?.toString();
  const found = once(state.research, key, () => answerResearch(state.research, state.projects, providers, request.method ?? 'GET', url, body));
  answer(response, found.status, found.value);
}

async function serveSavedViews(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'reports')) return refuseModule(response, 'reports');
  const body = request.method === 'GET' ? undefined : await readBody<unknown>(request);
  const key = request.headers['idempotency-key']?.toString();
  const found = answerSavedViews(state.savedViews, request.method ?? 'GET', url, body, key);
  answer(response, found.status, found.value);
}

async function serveAgency(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'reports')) return refuseModule(response, 'reports');
  const body = request.method === 'GET' ? undefined : await readBody<unknown>(request);
  const found = answerAgency(state.agency, state.projects, request.method ?? 'GET', url, body);
  answer(response, found.status, found.value);
}

function serveReport(state: State, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'reports')) return refuseModule(response, 'reports');
  const found = answerReport(url);
  answer(response, found.status, found.value);
}

async function serveVisibility(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'visibility')) return refuseModule(response, 'visibility');
  const body = request.method === 'GET' ? undefined : await readBody<unknown>(request);
  const projects = state.projects.map((project) => project.id);
  const found = answerVisibility(state.visibility, projects, request.method ?? 'GET', url, body);
  answer(response, found.status, found.value);
}

async function serveToolbox(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'toolbox')) return refuseModule(response, 'toolbox');
  const body = ['PUT', 'POST'].includes(request.method ?? '') ? await readBody<Record<string, unknown>>(request) : undefined;
  const found = answerToolbox(state.toolbox, request.method ?? 'GET', url, body);
  answer(response, found.status, found.value);
}

async function serveChat(state: State, request: IncomingMessage, response: ServerResponse, url: URL) {
  if (!answersFor(state, 'chat')) return refuseModule(response, 'chat');
  const body = ['PUT', 'POST'].includes(request.method ?? '') ? await readBody<Record<string, unknown>>(request) : {};
  await answerChat(state.chat, request, response, url, body);
}

const isServer = files.startsWith('http://');

const server = createServer(async (request, response) => {
  const url = new URL(request.url ?? '/', 'http://127.0.0.1');
  const handler = handlers[`${request.method} ${url.pathname}`];
  if (isOfAnotherWorkspace(request, url.pathname)) refusePage(response);
  else if (handler) await handler(stateFor(request), request, response, url);
  else if (url.pathname.startsWith(sharedPath)) serveShared(request, response, url.pathname);
  else if (isIdentityAddress(url.pathname)) await serveIdentity(stateFor(request), request, response, url);
  else if (isInvitationAddress(url.pathname)) await serveInvitation(stateFor(request), request, response, url);
  else if (isTeamAddress(url.pathname)) await serveTeam(stateFor(request), request, response, url);
  else if (url.pathname.startsWith(platformPath)) await servePlatform(request, response, url.pathname);
  else if (request.method === 'GET' && isOverviewAddress(url.pathname)) serveOverview(stateFor(request), response, url);
  else if (isOwnershipAddress(url.pathname)) serveOwnership(stateFor(request), request, response, url.pathname);
  else if (isAuditsAddress(url.pathname)) await serveAudits(stateFor(request), request, response, url);
  else if (isSiteDataAddress(url.pathname)) await serveSiteData(stateFor(request), request, response, url);
  else if (isAlertsAddress(url.pathname)) await serveAlerts(stateFor(request), request, response, url);
  else if (url.pathname === '/api/v1/usage') serveUsage(stateFor(request), response);
  else if (isResearchAddress(url.pathname)) await serveResearch(stateFor(request), request, response, url);
  else if (isAgencyAddress(url.pathname)) await serveAgency(stateFor(request), request, response, url);
  else if (isReportAddress(url.pathname)) serveReport(stateFor(request), response, url);
  else if (isSavedViewAddress(url.pathname)) await serveSavedViews(stateFor(request), request, response, url);
  else if (isVisibilityAddress(url.pathname)) await serveVisibility(stateFor(request), request, response, url);
  else if (isContentAddress(url.pathname)) await serveContent(stateFor(request), request, response, url);
  else if (isMentionsAddress(url.pathname)) await serveMentions(stateFor(request), request, response, url);
  else if (isSubmissionsAddress(url.pathname)) await serveSubmissions(stateFor(request), request, response, url);
  else if (isConnectionsAddress(url.pathname)) await serveConnections(stateFor(request), request, response, url);
  else if (isGitHubConnectionAddress(url.pathname)) await serveGitHubConnection(stateFor(request), request, response);
  else if (isProposalsAddress(url.pathname)) await serveProposals(stateFor(request), request, response, url);
  else if (isSharedReportAddress(url.pathname)) serveSharedReport(request, response, url);
  else if (isSharedAgencyAddress(url.pathname)) serveSharedAgency(request, response, url);
  else if (isBadgeImageAddress(url.pathname)) serveBadgeImage(response, url);
  else if (isToolboxAddress(url.pathname)) await serveToolbox(stateFor(request), request, response, url);
  else if (isChatAddress(url.pathname)) await serveChat(stateFor(request), request, response, url);
  else if (url.pathname.startsWith('/api/')) refuse(response, 404, 'Unknown operation.');
  else if (isServer) passOn(request, response, url.pathname);
  else serveFile(request, response, url.pathname);
});
// The real server keeps an idle connection open, where Node would close it after 5 s.
server.keepAliveTimeout = 0;
server.listen(Number(port), '127.0.0.1');
