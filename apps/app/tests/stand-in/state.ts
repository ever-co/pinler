// SPDX-License-Identifier: Apache-2.0
import type { Project } from '@ever-pinler/runtime-api-client';
import type { WordView } from '@ever-pinler/runtime-api-client/example';
import type { Boot, WorkspaceChoice } from '@ever-pinler/runtime-web-client';
import { agencyAtStart, type AgencyState } from './agency.ts';
import { type AlertsState, createAlerts, createMentionAlerts, createRunAlerts, withTheWeek } from './alerts.ts';
import type { AuditState } from './audits.ts';
import type { AccountState, KeyRecord, Method } from './accounts.ts';
import { type ChatState, createChatState } from './chat.ts';
import { type ContentState, createContent, withLongPlan, withPlan } from './content.ts';
import { demoSignUp, type IdentityState, startRefusals, type StartState } from './identity.ts';
import { answerRoutes, createMentions, type MentionsState, withManyMentions, withMentions, withSentPitches } from './mentions.ts';
import type { OwnershipState } from './ownership.ts';
import { createPeople, createTeam, createTeamOfMara, createTeamSomebodyJoins, ines, type PeopleState } from './people.ts';
import { createPlatform, type PlatformState } from './platform.ts';
import { type ConnectionsState, createConnections } from './connections.ts';
import { createResearch } from './research.ts';
import type { ResearchState } from './research-state.ts';
import { savedViewsAtStart, type SavedViewsState } from './saved-views.ts';
import { createSiteData, type SiteDataState } from './site-data.ts';
import { createSubmissions, type SubmissionsState } from './submissions.ts';
import { createToolbox, type ToolboxState } from './toolbox.ts';
import { createVisibility, type VisibilityState, withAnswersLeaving, withCeilingReached, withDailyTest, withLateApp, withTeam } from './visibility.ts';

/** What one browser of one test sees. Nothing is shared, so tests run side by side. */
export interface State {
  boot: Boot;
  projects: Project[];
  workspaces?: WorkspaceChoice;
  /** Answers with this refusal instead of the list of projects. */
  projectsFail?: { status: number; message: string };
  workspaceFails?: boolean;
  /** The words the example module keeps. */
  words: WordView[];
  /** Modules that refuse although the boot document still names them. */
  refusing?: string[];
  launchIsUsed?: boolean;
  platform: PlatformState;
  platformFails?: boolean;
  /** Refuses every change of a module or a plugin with this sentence. */
  changesFail?: string;
  /** The rules and the inbox of the alerts of each project. */
  alerts: AlertsState;
  /** The crawls of the site audit a test started. */
  audits: AuditState;
  /** The sources of the search figures a test connected, and the brand terms it saved. */
  siteData: SiteDataState;
  /** The providers of the workspace and their keys. */
  connections: ConnectionsState;
  /** The runs of each project, with what a test priced, scheduled and saved. */
  research: ResearchState;
  /** What the articles of each project cover, and its planned headlines. */
  content: ContentState;
  /** The buyer questions, the cited pages and the prospects of each project. */
  mentions: MentionsState;
  /** The agency reports of each project, with what clients approved for them. */
  agency: AgencyState;
  /** The reports somebody saved with their filters. */
  savedViews: SavedViewsState;
  /** The prompts of answer-engine visibility. */
  visibility: VisibilityState;
  /** The product profiles and the entries of directory and list submissions. */
  submissions: SubmissionsState;
  ownership: OwnershipState;
  /** The runs, connections, budget and people search of the toolbox. */
  toolbox: ToolboxState;
  /** The conversations of the chat, and where the account keeps it. */
  chat: ChatState;
  /** The sign-in calls the server received. */
  identity: IdentityState;
  /** What became of the invitations this person opened. */
  people: PeopleState;
  /** The installation has no key to seal accounts with, so GitHub cannot be connected. */
  noSealingKey?: boolean;
  /** Why Pinler sends no entries for the workspace now. */
  sendingOff?: string;
}

const projects: Project[] = [
  { id: 'harbor-cafe', name: 'Harbor Cafe', domain: 'harbor-cafe.example.com', market: 'US', language: 'en' },
  { id: 'green-bikes', name: 'Green Bikes', domain: 'green-bikes.example.com', market: 'GB', language: 'en' },
];

const sections = [
  'overview',
  'research',
  'runs',
  'answer-cohorts',
  'mentions',
  'schedules',
  'alerts',
  'watchlist',
  'audit-history',
  'actions',
  'briefs',
  'reports',
  'content',
  'submissions',
  'press',
  'saved-views',
  'providers',
];

const boot: Boot = {
  session: 'key',
  signIn: {
    methods: { everId: false, emailPassword: false, magicLink: false, social: [] },
    legal: {},
    demoRoles: [],
  },
  sourceOffer: true,
  modules: ['platform', 'projects', ...sections, 'audits', 'chat', 'connections', 'usage', 'fixture'],
  modulesOff: [],
};

const withWords: Boot = { ...boot, modules: [...boot.modules, 'words'] };
const withVisibility: Boot = { ...boot, modules: [...boot.modules, 'visibility'] };
const launch: Boot = { ...withWords, session: 'none', signIn: { ...boot.signIn, launchAddress: true } };
const few = ['platform', 'projects', 'words', 'alerts', 'overview', 'audits'];
const account: Boot = { ...boot, session: 'account', member: { role: 'owner' } };
// An installation run by Ever, which links to the other Ever apps.
const everApps = {
  platform: 'https://platform.example.com',
  works: 'https://works.example.com',
  teams: 'https://teams.example.com',
  gauzy: 'https://gauzy.example.com',
  rec: 'https://rec.example.com',
  traduora: 'https://traduora.example.com',
  tech: 'https://tech.example.com',
};
const mara = { ownerName: 'Mara Lind', ownerEmail: 'mara@example.com' };
const nobody: Boot = { ...boot, session: 'none' };
const legal = { terms: 'https://example.com/terms', privacy: 'https://example.com/privacy' };
const passwords: Boot = {
  ...nobody,
  signIn: { ...boot.signIn, legal, methods: { everId: false, emailPassword: true, magicLink: true, social: [] } },
};
const providers: Boot = {
  ...nobody,
  signIn: { ...boot.signIn, methods: { everId: true, emailPassword: true, magicLink: false, social: ['github'] } },
};
const demoRoles = [
  { id: 'owner', label: 'Owner' },
  { id: 'editor', label: 'Editor' },
];
const demoDoor: Boot = { ...nobody, signIn: { ...boot.signIn, demoRoles } };
// An account page of a workspace that offers every way to sign in but Facebook.
const everyMethod: Boot = {
  ...account,
  signIn: { ...boot.signIn, methods: { everId: true, emailPassword: true, magicLink: true, social: ['github', 'google', 'linkedin'] } },
};
const password: Method = { id: 'method-1', providerId: 'credential', canDisconnect: false };
// Ever ID is the only other way in that this workspace still offers, so it stays until another one is connected.
const github: Method = { id: 'method-3', providerId: 'github', canDisconnect: true };
const methods: Method[] = [
  password,
  { id: 'method-2', providerId: 'ever-id', canDisconnect: false },
  github,
  { id: 'method-4', providerId: 'facebook', canDisconnect: true },
];
const keys: KeyRecord[] = [
  {
    id: '00000000-0000-4000-8000-000000000002',
    name: 'Agency dashboard',
    scope: 'read',
    createdAt: '2026-11-02T09:30:00Z',
    expiresAt: '2036-01-31T09:30:00Z',
    revokedAt: null,
  },
  {
    id: '00000000-0000-4000-8000-000000000001',
    name: 'Old export',
    scope: 'research',
    createdAt: '2025-03-04T16:05:00Z',
    expiresAt: '2025-06-02T16:05:00Z',
    revokedAt: null,
  },
];
const accountOf = (made: Partial<AccountState>): { identity: IdentityState } => ({
  identity: { calls: [], account: { methods: [password], keys: [], ...made } },
});

// Nobody is signed in, and a person may start without an account.
const startDoor = (refusals: StartState['refusals'] = []) => ({
  boot: { ...providers, signIn: { ...providers.signIn, legal } },
  projects: [],
  identity: { ...accountOf({}).identity, start: { refusals } },
});
/** The providers of the workspace beside the routes that answer questions. */
const withAnswerRoutes = (): ConnectionsState => {
  const connections = createConnections();
  const kept = answerRoutes().map((provider) => ({ provider, saved: {}, savedAt: null, check: { state: 'none' as const }, usesOperatorsAccount: false }));
  return { providers: [...connections.providers, ...kept] };
};
const mentionsOf = (mentions: MentionsState) => ({ boot: account, projects, connections: withAnswerRoutes(), mentions });

/** The people and situations the tests begin with. */
const scenes = {
  key: () => ({ boot, projects }),
  account: () => ({ boot: account, projects }),
  nobody: () => ({ boot: nobody, projects }),
  // The doors of the sign-in card: a password and a mail link, the providers, and the roles of a demo.
  passwords: () => ({ boot: passwords, projects }),
  providers: () => ({ boot: providers, projects }),
  'demo-door': () => ({ boot: demoDoor, projects }),
  // The start without an account: open, refused once without words, and refused for too many from one network.
  'start-door': () => startDoor(),
  'start-stumbles': () => startDoor([startRefusals.silent]),
  'start-full': () => startDoor([startRefusals.network]),
  // The account pages: every method, a session too old to change them, one that ended, a read that fails once.
  'sign-in-methods': () => ({ boot: everyMethod, projects, ...accountOf({ methods, keys }) }),
  'last-method': () => ({ boot: everyMethod, projects, ...accountOf({ methods: [github] }) }),
  'old-session': () => ({ boot: everyMethod, projects, ...accountOf({ methods, keys, stale: true }) }),
  'ended-session': () => ({ boot: everyMethod, projects, ...accountOf({ ended: true }) }),
  'failing-read': () => ({ boot: everyMethod, projects, ...accountOf({ methods, keys, failingReads: 1 }) }),
  empty: () => ({ boot, projects: [] }),
  visitor: () => ({ boot: { ...account, visitor: { expiresAt: '2027-01-02T10:00:00Z' } }, projects }),
  // The same where the visitor can sign up and sign in.
  'visitor-door': () => ({
    boot: { ...account, visitor: { expiresAt: '2027-01-02T10:00:00Z' }, signIn: passwords.signIn },
    projects,
  }),
  // A workspace with more people and invitations in every state.
  team: () => ({ boot: account, projects, people: createTeam() }),
  // The same, where somebody joins with the open link at the moment an owner revokes it.
  'team-somebody-joins': () => ({ boot: account, projects, people: createTeamSomebodyJoins() }),
  demo: () => ({
    boot: {
      ...boot,
      signIn: { ...boot.signIn, demoRoles },
      demo: { role: 'Marketing lead', resetHours: 6, signUpUrl: demoSignUp },
    },
    projects,
  }),
  invited: () => ({
    boot: { ...account, member: { role: 'viewer' } },
    projects,
    people: createTeamOfMara(),
    workspaces: {
      userId: 'ines',
      current: 'user:mara',
      cleared: false,
      workspaces: [ines, { tenant: 'user:mara', role: 'viewer', ...mara }, { tenant: 'lab', role: 'editor', ownerName: ' ', ownerEmail: null }],
    },
  }),
  // Somebody whom Mara made an owner of her workspace, and who can sign in with another account.
  'co-owner': () => ({
    boot: account,
    projects,
    people: createTeamOfMara('owner'),
    workspaces: {
      userId: 'ines',
      current: 'user:mara',
      cleared: false,
      workspaces: [ines, { tenant: 'user:mara', role: 'owner', ...mara }],
    },
  }),
  'several-accounts': () => ({ boot: { ...account, signIn: passwords.signIn }, projects }),
  // An owner who also works in the workspace of Mara.
  'two-workspaces': () => ({
    boot: account,
    projects,
    workspaces: { userId: 'ines', current: ines.tenant, cleared: false, workspaces: [ines, { tenant: 'user:mara', role: 'owner', ...mara }] },
  }),
  'invited-empty': () => ({ boot: { ...account, member: { role: 'viewer' } }, projects: [] }),
  'choice-refused': () => ({
    boot: account,
    projects,
    workspaceFails: true,
    workspaces: { userId: 'ines', current: ines.tenant, cleared: false, workspaces: [ines, { tenant: 'user:mara', role: 'editor', ...mara }] },
  }),
  'list-fails': () => ({ boot, projects, projectsFail: { status: 503, message: 'Unable to reach the research API.' } }),
  ended: () => ({ boot, projects, projectsFail: { status: 401, message: 'Reconnect to your workspace.' } }),
  'switched-off': () => ({ boot: { ...boot, modules: ['platform', 'projects', ...sections], modulesOff: ['fixture'] }, projects }),
  // A build with the search figures of the site, which the old app does not have.
  'site-data': () => ({ boot: { ...account, modules: [...boot.modules, 'site-data'] }, projects }),
  // The same for somebody who only reads.
  'site-data-viewer': () => ({ boot: { ...account, modules: [...boot.modules, 'site-data'], member: { role: 'viewer' } }, projects }),
  'all-modules': () => ({
    boot: { ...withWords, modules: [...withWords.modules, 'visibility', 'site-data', 'toolbox'], session: 'account', member: { role: 'owner' } },
    projects,
  }),
  // The toolbox, for an owner and for a member who is no owner.
  toolbox: () => ({ boot: { ...account, modules: [...boot.modules, 'toolbox'] }, projects }),
  'ever-apps': () => ({ boot: { ...boot, everApps }, projects }),
  'toolbox-member': () => ({ boot: { ...account, modules: [...boot.modules, 'toolbox'], member: { role: 'editor' } }, projects }),
  // Ever SI with the tools, for a person with an account.
  chat: () => ({ boot: { ...account, modules: [...boot.modules, 'toolbox'] }, projects }),
  // Ever SI in a workspace whose operator set no model.
  'chat-no-model': () => ({ boot: { ...account, modules: [...boot.modules, 'toolbox'] }, projects, chat: createChatState(false) }),
  'visitor-no-model': () => ({ boot: { ...account, visitor: { expiresAt: '2027-01-02T10:00:00Z' } }, projects, chat: createChatState(false) }),
  // The operator left out everything else, and the workspace switched one of the rest off.
  'left-out': () => ({ boot: { ...boot, modules: ['platform', 'projects', 'overview', 'runs'], modulesOff: ['alerts'] }, projects }),
  // Every part of Home that no feature of the release brings yet, one of them with a mistake in it.
  'home-blocks': () => ({ boot: { ...boot, modules: [...boot.modules, 'home-blocks'] }, projects }),
  // A build without the module of the figures, and a workspace that switched it off.
  'no-figures': () => ({ boot: { ...boot, modules: boot.modules.filter((id) => id !== 'overview') }, projects }),
  'figures-off': () => ({
    boot: { ...boot, modules: boot.modules.filter((id) => id !== 'overview'), modulesOff: ['overview'] },
    projects,
  }),
  // A build without the module of projects, and a workspace that switched it off.
  'no-projects': () => ({ boot: { ...boot, modules: boot.modules.filter((id) => id !== 'projects') }, projects }),
  'projects-off': () => ({
    boot: { ...boot, modules: boot.modules.filter((id) => id !== 'projects'), modulesOff: ['projects'] },
    projects,
  }),
  launch: () => ({ boot: launch, projects }),
  'few-modules': () => ({
    boot: { ...launch, modules: few, modulesOff: launch.modules.filter((id) => !few.includes(id)) },
    projects,
  }),
  'module-refuses': () => ({ boot: withWords, projects, refusing: ['words'] }),
  'settings-fail': () => ({ boot, projects, platformFails: true }),
  visibility: () => ({ boot: withVisibility, projects }),
  // The same for a member who is no owner.
  'visibility-member': () => ({ boot: { ...withVisibility, session: 'account', member: { role: 'editor' } }, projects }),
  // An inbox longer than one page.
  'alerts-many': () => ({ boot, projects, alerts: createAlerts(projects, true) }),
  // An inbox with what the mentions of the project told.
  'alerts-mentions': () => ({ ...mentionsOf(withMentions(createMentions(projects), 'harbor-cafe')), alerts: createMentionAlerts(projects) }),
  // An inbox with what two runs of the project told.
  'alerts-runs': () => ({ boot, projects, alerts: createRunAlerts(projects) }),
  // The mentions of a project: nothing yet, in use, with pitches, longer than one page, and in the eyes of a viewer.
  mentions: () => mentionsOf(createMentions(projects)),
  'mentions-full': () => mentionsOf(withMentions(createMentions(projects), 'harbor-cafe')),
  'mentions-pitches': () => mentionsOf(withSentPitches(createMentions(projects), 'harbor-cafe')),
  'mentions-many': () => mentionsOf(withManyMentions(createMentions(projects), 'harbor-cafe')),
  'mentions-viewer': () => ({
    ...mentionsOf(withMentions(createMentions(projects), 'harbor-cafe')),
    boot: { ...account, member: { role: 'viewer' } },
  }),
  // The content plan of a project in use, and the same in the eyes of a viewer.
  content: () => ({ boot: account, projects, content: withPlan(createContent(projects), 'harbor-cafe') }),
  'content-long': () => ({ boot: account, projects, content: withLongPlan(createContent(projects), 'harbor-cafe') }),
  'content-viewer': () => ({
    boot: { ...account, member: { role: 'viewer' } },
    projects,
    content: withPlan(createContent(projects), 'harbor-cafe'),
  }),
  // Every module with its records, in the eyes of a viewer.
  'viewer-everywhere': () => ({
    ...mentionsOf(withSentPitches(withMentions(createMentions(projects), 'harbor-cafe'), 'harbor-cafe')),
    boot: { ...account, modules: [...withWords.modules, 'visibility', 'site-data', 'toolbox'], member: { role: 'viewer' } },
    content: withPlan(createContent(projects), 'harbor-cafe'),
  }),
  // A plan that asks 10 prompts per project, after a plan that asked more.
  'visibility-downgraded': () => ({ boot: withVisibility, projects, visibility: createVisibility(10) }),
  // The made-up app stopped answering past its grace.
  'visibility-late': () => ({ boot: withVisibility, projects, visibility: withLateApp(createVisibility()) }),
  // The monthly ceiling paused the checks of the made-up project.
  'visibility-leaving': () => ({ boot: withVisibility, projects, visibility: withAnswersLeaving(createVisibility()) }),
  'visibility-ceiling': () => ({ boot: withVisibility, projects, visibility: withCeilingReached(createVisibility()) }),
  // The operator set a daily test question for every route.
  'visibility-tested': () => ({ boot: withVisibility, projects, visibility: withDailyTest(createVisibility()) }),
  // Three people work on the made-up project, and one wrote about a prompt.
  'visibility-team': () => ({ boot: { ...withVisibility, session: 'account', member: { role: 'owner' } }, projects, visibility: withTeam(createVisibility()), alerts: withTheWeek(createAlerts(projects)) }),
  'no-sealing-key': () => ({ boot: account, projects, noSealingKey: true }),
  // The workspace switched the plugin off that sends through GitHub.
  'sending-off': () => ({
    boot: account,
    projects,
    sendingOff: 'Sending through GitHub is switched off for this workspace. Send this entry from your agent or by hand.',
  }),
  'changes-fail': () => ({
    boot,
    projects,
    changesFail:
      'Keys cannot be saved, because this installation has no key to seal them with. Whoever runs it can set PINLER_CREDENTIALS_SECRET.',
  }),
} satisfies Record<string, () => object>;

export type Scene = keyof typeof scenes;

export function createState(scene: string): State {
  const make = scenes[scene as Scene] ?? scenes.key;
  const made = structuredClone(make());
  const fresh = {
    words: [],
    platform: createPlatform(),
    alerts: createAlerts(made.projects),
    audits: { started: {} },
    siteData: createSiteData(made.projects),
    connections: createConnections(),
    research: createResearch(made.projects),
    content: createContent(made.projects),
    mentions: createMentions(made.projects),
    agency: agencyAtStart(),
    savedViews: savedViewsAtStart(),
    visibility: createVisibility(),
    submissions: createSubmissions(made.projects),
    ownership: {},
    toolbox: createToolbox(),
    chat: createChatState(),
    identity: accountOf({}).identity,
    people: createPeople(),
  };
  const state = { ...fresh, ...made } as State;
  if (state.noSealingKey) state.submissions.github.storageAvailable = false;
  if (state.sendingOff) state.submissions.github.sendingOff = state.sendingOff;
  return state;
}
