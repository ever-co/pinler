// SPDX-License-Identifier: Apache-2.0
// The pages of the reference app to take pictures of, grouped by who is signed in.
import { workspaceClient } from './client.mjs';
import { visitorSite } from './people.mjs';
import { addresses } from './settings.mjs';

const sections = ['overview', 'research', 'runs', 'answer-cohorts', 'mentions', 'schedules', 'alerts', 'watchlist', 'audit-history',
  'actions', 'briefs', 'reports', 'agency-reports', 'content', 'submissions', 'press', 'saved-views', 'providers', 'si'];

const press = (name) => (page) => page.getByRole('button', { name, exact: true }).click();

// The text of a label holds the options of the list inside it, so the label is recognised by how it starts.
const choose = (label, option, position = 0) => async (page) => {
  const lists = page.locator('main label', { hasText: new RegExp('^\\s*' + label) }).locator('select').filter({ visible: true });
  const list = lists.nth(position);
  const texts = await list.locator('option').allTextContents();
  const index = texts.findIndex((text) => text.startsWith(option));
  if (index < 0) throw new Error('"' + label + '" has no choice "' + option + '".');
  await list.selectOption({ index });
};

const inTurn = (...acts) => async (page) => {
  for (const act of acts) await act(page);
};

// The forms, choices and filters that no panel opens. None of them saves anything.
const views = [
  ['mentions', 'questions-form', press('Edit questions')],
  ['mentions', 'schedule-preview', press('Preview the runs')],
  ['mentions', 'prospects-shortlisted', choose('Show', 'Shortlisted')],
  ['mentions', 'prospects-skipped', choose('Show', 'Skipped')],
  ['mentions', 'pitches-approved', choose('Show', 'Approved', 1), true],
  ['mentions', 'pitches-sent', choose('Show', 'Sent', 1), true],
  ['mentions', 'pitches-skipped', choose('Show', 'Skipped', 1), true],
  ['content', 'settings-form', press('Edit settings')],
  ['content', 'new-page-set', press('New page set')],
  ['submissions', 'profile-form', press('Edit profile')],
  ['submissions', 'campaign-form', press('Edit')],
  ['submissions', 'all-targets', press('Show all 12')],
  ['press', 'approved', choose('Show', 'Approved'), true],
  ['press', 'archived', choose('Show', 'Archived'), true],
  ['saved-views', 'archived', choose('Show', 'Archived')],
  ['reports', 'source-availability', choose('Report', 'Source availability'), true],
  ['agency-reports', 'with-sources', choose('Managed report', 'Quarterly visibility'), true],
  ['audit-history', 'comparison', inTurn((page) => page.getByRole('button', { name: 'Use as baseline' }).nth(2).click(),
    (page) => page.getByRole('button', { name: 'Use as current' }).first().click())],
  // A supplier that is not set up cannot be chosen.
  ...['Answer evidence import', 'Brave Answers', 'Archived rank fixture'].map((provider) =>
    ['research', provider.toLowerCase().replaceAll(' ', '-'), choose('Provider', provider)]),
];

// One run of every kind, as its own page shows it.
async function runPages(api, project) {
  const runs = await api.get('projects/' + project + '/runs?limit=200');
  const kinds = new Map();
  for (const run of runs) {
    const name = run.status === 'failed' ? 'failed' : run.capability;
    if (!kinds.has(name)) kinds.set(name, run.id);
  }
  return [...kinds].map(([name, id]) => ({ section: 'run-' + name, state: 'full', path: '/projects/' + project + '/runs/' + id }));
}

// The start page while it works and when the server says no. The app itself answers in a moment and only a few times an hour.
const refuseStart = (route) => {
  if (route.request().method() === 'GET') return route.fallback();
  return route.fulfill({ status: 429, json: { message: 'Too many new workspaces from this network. Sign in, or try again later.' } });
};
const startAnswer = (answer) => (page) => page.route(addresses.web + '/api/auth/anonymous', answer);
const startPages = [
  { state: 'opening', before: startAnswer(() => undefined) },
  { state: 'refused', before: startAnswer(refuseStart) },
  { state: 'switched-off', before: startAnswer((route) => route.fulfill({ status: 404, json: {} })) },
].map((page) => ({ section: 'start', path: '/start', ...page }));
const startRequest = { section: 'start', state: 'opening-request', before: startAnswer(() => undefined),
  path: '/start#prompt=' + encodeURIComponent('How does slotwise.example.com show up in answers?') };

function signedOut({ project, report, badge, agencyReport, invitation }) {
  const submissions = '/shared/submissions/' + project;
  const agency = '/shared/agency/' + agencyReport.reportId;
  const wrong = 'A'.repeat(43);
  return [
    { section: 'sign-in', state: 'full', path: '/' },
    { section: 'sign-in', state: 'create-account', path: '/', act: press('Create an account') },
    { section: 'sign-in', state: 'forgot-password', path: '/', act: press('Forgot password?') },
    { section: 'sign-in', state: 'email-link', path: '/', act: press('Email me a sign-in link') },
    { section: 'sign-in', state: 'access-key', path: '/', act: press('Use a workspace access key') },
    { section: 'reset-password', state: 'without-link', path: '/reset-password' },
    { section: 'join', state: 'without-link', path: '/join' },
    { section: 'join', state: 'signed-out', path: '/join#' + invitation },
    ...startPages,
    startRequest,
    { section: 'shared-submissions', state: 'full', path: submissions + '#' + report.token },
    { section: 'shared-submissions', state: 'unavailable', path: submissions + '#pssr_' + wrong },
    { section: 'shared-agency', state: 'full', path: agency + '#' + agencyReport.token },
    { section: 'shared-agency', state: 'unavailable', path: agency + '#pshr_' + wrong },
    { section: 'listed', state: 'full', path: '/listed/' + badge.badgeId },
    { section: 'listed', state: 'off', path: '/listed/plb_' + 'A'.repeat(22) },
    { section: 'not-found', state: 'full', path: '/nothing-here' },
  ];
}

export async function captureSets(keys, example) {
  const { project, emptyProject } = example;
  const inProject = (id, state) => sections.map((section) => ({ section, state, path: '/projects/' + id + '/' + section }));
  const studio = [
    { section: 'workspace', state: 'full', path: '/' },
    ...inProject(project, 'full'),
    ...views.map(([section, state, act, open = false]) => ({ section, state, act, open, path: '/projects/' + project + '/' + section })),
    ...(await runPages(workspaceClient(keys.workspaces.studio), project)),
    { section: 'workspace-providers', state: 'full', path: '/providers' },
    { section: 'print-submissions', state: 'full', path: '/print/submissions/' + project },
    { section: 'print-outreach', state: 'full', path: '/print/outreach/' + project },
  ];
  const account = (state) => [
    { section: 'account-team', state, path: '/account/team' },
    { section: 'account-integration-keys', state, path: '/account/integration-keys' },
    { section: 'account-workspace', state, path: '/' },
    { section: 'account-sign-in', state, path: '/account/sign-in' },
  ];
  const shared = (state) => [
    { section: 'account-team', state, path: '/account/team' },
    { section: 'account-workspace', state, path: '/' },
    { section: 'workspace-providers', state, path: '/providers' },
  ];
  const visitor = [
    { section: 'visitor-workspace', state: 'full', path: '/' },
    { section: 'visitor-account', state: 'full', path: '/account/team', asksToSignIn: true },
    { section: 'visitor-si', state: 'request', path: '/start#prompt=' + encodeURIComponent('How does ' + visitorSite + ' show up in answers?') },
    { section: 'visitor-new-project', state: 'request', path: '/start#prompt=' + encodeURIComponent('Check another.example.com') },
  ];
  const { invitation, sharedWorkspace } = example;
  return [
    { pages: signedOut(example) },
    { who: 'visitor', pages: visitor },
    { who: 'owner', pages: account('owner') },
    { who: 'editor', pages: [...account('editor'), { section: 'join', state: 'signed-in', path: '/join#' + invitation }] },
    { who: 'linked', pages: [{ section: 'account-sign-in', state: 'connected', path: '/account/sign-in' }] },
    { who: 'editor', workspace: sharedWorkspace, pages: shared('editor-of-a-team') },
    { who: 'viewer', workspace: sharedWorkspace, pages: shared('viewer-of-a-team') },
    { key: keys.workspaces.limited, pages: [{ section: 'workspace', state: 'no-project', path: '/' }] },
    { key: keys.workspaces.empty, pages: inProject(emptyProject, 'empty') },
    { key: keys.workspaces.studio, pages: studio },
  ];
}
