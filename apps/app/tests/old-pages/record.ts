// SPDX-License-Identifier: Apache-2.0
// Records how the pages of the old app answer, from a running reference app, into `answers.json` beside this file.
// Run: node apps/app/tests/old-pages/record.ts --app http://127.0.0.1:24311 --keys <the keys.json of that reference app>
import { readFileSync, writeFileSync } from 'node:fs';
import { parseArgs } from 'node:util';

type Who = 'signed out' | 'key holder';

interface Asked {
  path: string;
  method?: 'GET' | 'POST';
  form?: string;
}

const project = 'harbor-cafe';
const sections = [
  'overview', 'research', 'runs', 'answer-cohorts', 'mentions', 'schedules', 'alerts', 'watchlist', 'audit-history',
  'actions', 'briefs', 'reports', 'agency-reports', 'content', 'submissions', 'press', 'saved-views', 'providers', 'si',
];
const allowedShapes = [
  '/',
  '/providers',
  '/projects/new',
  `/projects/${project}`,
  ...sections.map((section) => `/projects/${project}/${section}`),
  `/projects/${project}/runs/run-1`,
];
const refusedShapes = [
  '/unknown',
  '/providers/extra',
  '/projects',
  `/projects/${project}/unknown`,
  `/projects/${project}/research/run-1`,
  `/projects/${project}/runs/run-1/extra`,
  `/projects/${project}/runs/run.1`,
  '/projects/harbor.cafe',
  '/projects/harbor%20cafe',
  `/PROJECTS/${project}`,
];
const otherPages = [
  '/account/team',
  '/account/integration-keys',
  '/account/sign-in',
  '/start',
  '/join',
  '/reset-password',
  '/listed/not-a-badge',
  `/print/outreach/${project}`,
  `/print/submissions/${project}`,
  '/shared/agency/report-1',
  `/shared/submissions/${project}`,
];
// A slash at the end: a frame address in a project and outside one, a refused one, the account, start, join, reset, shared
// and listed pages, and one with a query.
const slashShapes = [
  `/projects/${project}/overview/`,
  '/providers/',
  '/projects/',
  '/account/team/',
  '/start/',
  '/join/',
  '/reset-password/',
  '/shared/agency/report-1/',
  '/listed/not-a-badge/',
  `/projects/${project}/overview/?tab=1&x=a%20b`,
];
// The query is never part of the shape: the reset form with its token, a refusal of the sign-in, and a query nobody reads.
const queryShapes = [
  '/reset-password?token=made-up-token',
  '/account/sign-in?error=1',
  '/?x=1',
  '/providers?x=1',
  '/unknown?x=1',
];
const forms: Asked[] = [
  { path: '/', method: 'POST', form: 'email=ines%40example.com' },
  { path: '/reset-password', method: 'POST', form: 'password=a-made-up-password' },
  // The old reset form exists only with a token and posts back to its own address, query included.
  { path: '/reset-password?token=made-up-token', method: 'POST', form: 'password=a-made-up-password&repeat=a-made-up-password' },
];
// The status every address of a group gets from the old app, whoever asks. Another status stops the recorder, so a line
// never stands in a group that its answer contradicts. The other groups have no single status.
const statusOfGroup: Record<string, number> = { allowed: 200, refused: 404, slash: 308 };
const keptHeaders = ['content-type', 'location', 'cache-control', 'x-frame-options', 'content-security-policy', 'referrer-policy'];
const metaNames = ['description', 'application-name', 'robots', 'referrer'];

function headersOf(response: Response) {
  const kept: Record<string, string> = {};
  for (const name of keptHeaders) {
    const value = response.headers.get(name);
    if (value !== null) kept[name] = value;
  }
  return kept;
}

function decoded(text: string) {
  return text.replaceAll('&amp;', '&').replaceAll('&#x27;', "'").replaceAll('&quot;', '"').replaceAll('&lt;', '<').replaceAll('&gt;', '>');
}

// Every tag of a kind, in the order of the page: the old app streams some of them after the first part. `forms` counts the
// forms the page holds before any script runs, so the sign-in screen and the reset form show where they stand.
function tagsOf(html: string) {
  const titles = [...html.matchAll(/<title>([^<]*)<\/title>/g)].map((match) => decoded(match[1] ?? ''));
  const meta: Record<string, string[]> = {};
  for (const name of metaNames) {
    const pattern = new RegExp(`<meta name="${name}" content="([^"]*)"`, 'g');
    const found = [...html.matchAll(pattern)].map((match) => decoded(match[1] ?? ''));
    if (found.length) meta[name] = found;
  }
  const formCount = [...html.matchAll(/<form[\s>]/g)].length;
  return { titles, meta, forms: formCount };
}

async function answerOf(app: string, asked: Asked, cookie: string) {
  const headers = new Headers({ origin: app, 'user-agent': 'old-pages-recorder' });
  if (cookie) headers.set('cookie', cookie);
  if (asked.form !== undefined) headers.set('content-type', 'application/x-www-form-urlencoded');
  const response = await fetch(app + asked.path, { method: asked.method ?? 'GET', headers, body: asked.form, redirect: 'manual' });
  const answer = { status: response.status, headers: headersOf(response) };
  const isPage = answer.headers['content-type']?.startsWith('text/html') ?? false;
  if (!isPage) return answer;
  return { ...answer, ...tagsOf(await response.text()) };
}

async function sessionCookie(app: string, key: string) {
  const answer = await fetch(app + '/api/session', {
    method: 'POST',
    headers: { origin: app, 'content-type': 'application/json' },
    body: JSON.stringify({ token: key }),
  });
  if (answer.status !== 200) throw new Error(`The reference app refused the key: ${answer.status}.`);
  const sealed = answer.headers.getSetCookie().find((cookie) => cookie.startsWith('pinler_session='));
  if (sealed === undefined) throw new Error('The reference app set no session cookie.');
  const [nameAndValue] = sealed.split(';');
  return nameAndValue ?? '';
}

async function record(app: string, keysFile: string) {
  const keys = JSON.parse(readFileSync(keysFile, 'utf8'));
  const cookies: Record<Who, string> = { 'signed out': '', 'key holder': await sessionCookie(app, keys.workspaces.empty) };
  const groups = { allowed: allowedShapes, refused: refusedShapes, other: otherPages, slash: slashShapes, query: queryShapes };
  const lines: string[] = [];
  for (const [group, paths] of Object.entries(groups)) {
    for (const path of paths) {
      for (const who of Object.keys(cookies) as Who[]) {
        const answer = await answerOf(app, { path }, cookies[who]);
        const expected = statusOfGroup[group];
        const misplaced = expected !== undefined && answer.status !== expected;
        if (misplaced) throw new Error(`${path} answered ${answer.status} to ${who}, so it does not belong in the group ${group}.`);
        lines.push(JSON.stringify({ group, who, path, ...answer }));
      }
    }
  }
  for (const asked of forms) {
    for (const who of Object.keys(cookies) as Who[]) {
      lines.push(JSON.stringify({ group: 'form', who, ...asked, ...(await answerOf(app, asked, cookies[who])) }));
    }
  }
  return '{\n"from": "the reference app of the old code, apps/web",\n"answers": [\n' + lines.join(',\n') + '\n]\n}\n';
}

const { values } = parseArgs({ options: { app: { type: 'string' }, keys: { type: 'string' } } });
if (!values.app || !values.keys) throw new Error('Give --app <address of the reference app> and --keys <its keys.json>.');
const answers = await record(values.app.replace(/\/+$/, ''), values.keys);
writeFileSync(new URL('answers.json', import.meta.url), answers);
