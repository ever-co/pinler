// SPDX-License-Identifier: Apache-2.0
// The module that shows and changes what a workspace switched, set and connected. Its sentences are those of the
// server, and everything else here is made up.
import type { FieldProblem } from '@ever-pinler/runtime-api-client';
import type {
  FormField,
  Lock,
  Module,
  Plugin,
  SaveAccount,
  SaveMoreAccount,
  SaveSettings,
} from '@ever-pinler/runtime-api-client/platform';
import type { Boot } from '@ever-pinler/runtime-web-client';
import type { State } from './state.ts';

export interface PlatformState {
  plugins: Plugin[];
  /** How often the list is read before the check of the last change ends. */
  readsUntilChecked: number;
}

export interface PlatformAnswer {
  status: number;
  value: unknown;
}

// In the order the server puts its modules together. The run history and the press are no modules of their own there:
// here they are the ones that another module needs and that is a preview.
const described: Record<string, [title: string, summary: string]> = {
  audits: ['Site audit', 'Crawls the site of a project, finds its problems and says how to fix each.'],
  chat: ['Chat', 'Ask in plain words, and a model does the work with the tools of Pinler, asking first before anything that costs money.'],
  connections: ['Connections', 'The accounts this workspace connects at research suppliers, answer engines and code hosts.'],
  content: ['Content', 'Plans, writes and publishes pages.'],
  mentions: ['Mentions', 'The questions buyers ask answer engines, and the pages worth asking for a mention.'],
  overview: ['Overview', 'The state of a project on one page.'],
  platform: ['Modules and plugins', 'Shows what runs here and switches it on and off.'],
  projects: ['Projects', 'The sites a workspace works on, and the proof that they are its own.'],
  reports: ['Reports', 'Reports of a project made of its classified answers, each with the evidence behind it.'],
  research: ['Research', 'Asks search engines and answer engines what they show.'],
  runs: ['Run history', 'Keeps every check with its evidence.'],
  usage: ['Usage', 'Counts the metered runs of a workspace by month, and keeps them under the limit of the operator.'],
  visibility: ['Visibility in answers', 'How answer engines speak of your brand, beside whom, and from which pages.'],
  'site-data': ['Site data', 'Your own search and visit data, read every day from the accounts you connect.'],
  submissions: ['Submissions', 'Sends the product to directories and follows the answers.'],
  press: ['Press', 'Writes press releases and keeps the list of contacts.'],
  toolbox: ['Toolbox', 'Finds, prices and runs tools for marketing, sales, people and search work.'],
  alerts: ['Alerts', 'Tells you when something changed in a run.'],
  words: ['Words', 'Keeps a list of words. An example for people who build modules.'],
};

const alwaysOn = (title: string): Lock => ({ reason: 'always_on', sentence: `${title} is always on.` });

function lockOf(id: string, title: string, on: readonly string[]): Lock | null {
  if (['platform', 'projects', 'usage'].includes(id)) return alwaysOn(title);
  const isNeeded = id === 'runs' && on.includes('alerts');
  if (isNeeded) return { reason: 'needed_by', sentence: `${title} stays on, because Alerts needs it.` };
  return null;
}

/** Switches a module of this installation, as the server then tells it at the next start of the app. */
export function switchIn(boot: Boot, id: string, on: boolean) {
  const others = (ids: string[]) => ids.filter((one) => one !== id);
  boot.modules = others(boot.modules);
  boot.modulesOff = others(boot.modulesOff);
  const list = on ? boot.modules : boot.modulesOff;
  list.push(id);
}

function modulesOf({ boot }: State): Module[] {
  const installed = new Set([...boot.modules, ...boot.modulesOff]);
  const ids = Object.keys(described).filter((id) => installed.has(id));
  return ids.map((id) => {
    const [title, summary] = described[id] ?? [id, ''];
    const phase = id === 'press' ? 'preview' : 'stable';
    return { id, title, summary, version: '0.1.0', phase, on: boot.modules.includes(id), lock: lockOf(id, title, boot.modules) };
  });
}

const base = { version: '0.1.0', phase: 'stable', on: true, lock: null, fake: false, configured: true } as const;
const nothingSaved = { account: null, usesOperatorsAccount: false, check: null } as const;

const mailSettings: FormField[] = [
  { name: 'sender', label: 'Name of the sender', type: 'text', required: true, maxLength: 60, placeholder: 'Green Bikes' },
  { name: 'footer', label: 'Text below every mail', type: 'textarea', required: false, maxLength: 400 },
  {
    name: 'limit',
    label: 'Mails a day',
    type: 'number',
    required: false,
    minimum: 1,
    maximum: 5000,
    whole: true,
    help: 'More mails wait until the next day.',
  },
  { name: 'digest', label: 'One mail a day instead of many', type: 'switch', required: false },
  {
    name: 'security',
    label: 'Connection',
    type: 'select',
    required: true,
    choices: [
      { value: 'tls', label: 'Encrypted from the start' },
      { value: 'starttls', label: 'Encrypted after the greeting' },
    ],
  },
];

export const createPlatform = (): PlatformState => ({
  readsUntilChecked: 0,
  plugins: [
    {
      ...base,
      ...nothingSaved,
      moreAccounts: [],
      id: 'example-search',
      title: 'Example Search',
      summary: 'Reads public search results for a question, a country and a language.',
      configured: false,
      settingsForm: [
        { name: 'results', label: 'Results to read', type: 'number', required: false, minimum: 10, maximum: 100, whole: true },
      ],
      settings: { results: 20 },
      accountForm: { fields: [{ name: 'token', label: 'Access token', secret: true, required: true }], anyOf: [] },
    },
    {
      ...base,
      id: 'mail-server',
      title: 'Mail server',
      summary: 'Sends mail through a server of your own.',
      settingsForm: mailSettings,
      settings: { sender: 'Harbor Cafe', limit: 200, digest: false, security: 'tls' },
      accountForm: {
        fields: [
          { name: 'host', label: 'Address of the server', secret: false, required: true },
          { name: 'user', label: 'User name', secret: false, required: false },
          { name: 'password', label: 'Password', secret: true, required: true },
        ],
        anyOf: [],
      },
      account: {
        filled: ['host', 'user', 'password'],
        shown: { host: 'mail.example.com', user: 'harbor' },
        savedAt: '2026-12-10T09:30:00Z',
      },
      moreAccounts: [],
      usesOperatorsAccount: false,
      check: { state: 'passed', message: null },
    },
    {
      ...base,
      ...nothingSaved,
      moreAccounts: [],
      id: 'example-model',
      title: 'Example Model',
      summary: 'Answers in the assistant and writes drafts.',
      phase: 'preview',
      settingsForm: [],
      settings: {},
      accountForm: {
        fields: [
          { name: 'site', label: 'Address of the service', secret: false, required: false },
          { name: 'key', label: 'Access key', secret: true, required: false },
          { name: 'client', label: 'Client id', secret: true, required: false },
          { name: 'secret', label: 'Client secret', secret: true, required: false },
        ],
        anyOf: [['key'], ['client', 'secret']],
      },
      usesOperatorsAccount: true,
    },
    {
      ...base,
      ...nothingSaved,
      moreAccounts: [],
      id: 'made-up-data',
      title: 'Made-up data',
      summary: 'Answers every question with examples.',
      fake: true,
      lock: { reason: 'chosen_by_operator', sentence: 'Made-up data was chosen by the operator for everybody here.' },
      settingsForm: [],
      settings: {},
      accountForm: null,
    },
    {
      ...base,
      ...nothingSaved,
      moreAccounts: [],
      id: 'folder',
      title: 'Folder of files',
      summary: 'Writes finished pages into a folder on the server.',
      phase: 'retiring',
      on: false,
      settingsForm: [{ name: 'path', label: 'Name of the folder', type: 'text', required: true }],
      settings: { path: 'pages' },
      accountForm: null,
    },
  ],
});

/** What somebody reads who may change nothing. */
const withoutValues = (plugin: Plugin): Plugin => ({
  ...plugin,
  settingsForm: [],
  settings: {},
  accountForm: null,
  account: null,
  moreAccounts: [],
});

const done = (value: unknown): PlatformAnswer => ({ status: 200, value });
const refuse = (status: number, code: string, message: string, errors?: FieldProblem[]): PlatformAnswer => ({
  status,
  value: { status, code, message, errors },
});
const invalid = (errors: FieldProblem[]) =>
  refuse(400, 'invalid', 'Some values are not right. Correct them and save again.', errors);

/** What the check of a plugin says when it passed. Most say nothing. */
const passedChecks: Record<string, string> = { 'mail-server': 'The mail server takes mail from this sender.' };

/** The check of the last change ends after a few reads, as the job of the server does after a moment. */
function endChecks(platform: PlatformState) {
  if (platform.readsUntilChecked > 0) {
    platform.readsUntilChecked -= 1;
    return;
  }
  for (const plugin of platform.plugins) {
    if (plugin.check?.state !== 'waiting') continue;
    const isUnknown = plugin.settings.sender === 'Nobody';
    if (isUnknown) plugin.check = { state: 'failed', message: 'The mail server does not know this sender.' };
    else plugin.check = { state: 'passed', message: passedChecks[plugin.id] ?? null };
  }
}

function startCheck(platform: PlatformState, plugin: Plugin) {
  plugin.check = { state: 'waiting', message: null };
  platform.readsUntilChecked = 1;
}

function saveSettings(platform: PlatformState, plugin: Plugin, { settings }: SaveSettings): PlatformAnswer {
  const problems: FieldProblem[] = [];
  for (const { name, required } of plugin.settingsForm) {
    if (required && settings[name] === undefined) problems.push({ path: name, message: 'It must be filled in.' });
  }
  // A rule that only the server knows.
  if (settings.sender === 'Everybody') problems.push({ path: 'sender', message: 'It must be the name of one sender.' });
  if (problems.length > 0) return invalid(problems);
  plugin.settings = settings;
  startCheck(platform, plugin);
  return done(plugin);
}

function saveAccount(platform: PlatformState, plugin: Plugin, { fields }: SaveAccount): PlatformAnswer {
  const problems: FieldProblem[] = [];
  for (const [path, value] of Object.entries(fields)) {
    if (value?.trim() === '') problems.push({ path, message: 'It must be filled in.' });
  }
  if (problems.length > 0) return invalid(problems);
  const secrets = new Set(plugin.accountForm?.fields.filter(({ secret }) => secret).map(({ name }) => name));
  const filled = new Set(plugin.account?.filled);
  const shown = { ...plugin.account?.shown };
  for (const [name, value] of Object.entries(fields)) {
    if (value === null) {
      filled.delete(name);
      delete shown[name];
      continue;
    }
    filled.add(name);
    if (!secrets.has(name)) shown[name] = value;
  }
  plugin.account = { filled: [...filled], shown, savedAt: new Date().toISOString() };
  plugin.configured = true;
  plugin.usesOperatorsAccount = false;
  startCheck(platform, plugin);
  return done(plugin);
}

/** The id of the next account beside the first one. The server makes them; here they count up. */
let accountsMade = 0;

function addMoreAccount(plugin: Plugin, { label, fields }: SaveMoreAccount): PlatformAnswer {
  const problems: FieldProblem[] = [];
  if (label.trim() === '') problems.push({ path: 'label', message: 'It must be filled in.' });
  for (const [path, value] of Object.entries(fields)) {
    if (value?.trim() === '') problems.push({ path, message: 'It must be filled in.' });
  }
  if (problems.length > 0) return invalid(problems);
  accountsMade += 1;
  const id = `00000000-0000-4000-8000-${String(accountsMade).padStart(12, '0')}`;
  const secrets = new Set(plugin.accountForm?.fields.filter(({ secret }) => secret).map(({ name }) => name));
  const entries = Object.entries(fields).filter((entry): entry is [string, string] => entry[1] !== null);
  const shown = Object.fromEntries(entries.filter(([name]) => !secrets.has(name)));
  const account = { filled: entries.map(([name]) => name), shown, savedAt: new Date().toISOString() };
  plugin.moreAccounts.push({ id, label: label.trim(), account });
  return done(plugin);
}

function changePlugin(platform: PlatformState, plugin: Plugin, change: string, body: unknown): PlatformAnswer {
  if (change === 'PATCH ') {
    plugin.on = (body as { on: boolean }).on;
    return done(plugin);
  }
  if (change === 'PUT settings') return saveSettings(platform, plugin, body as SaveSettings);
  if (change === 'PATCH account') return saveAccount(platform, plugin, body as SaveAccount);
  if (change === 'POST accounts') return addMoreAccount(plugin, body as SaveMoreAccount);
  if (change.startsWith('DELETE accounts/')) {
    const account = change.slice('DELETE accounts/'.length);
    plugin.moreAccounts = plugin.moreAccounts.filter(({ id }) => id !== account);
    return done(plugin);
  }
  plugin.account = null;
  plugin.configured = false;
  plugin.check = null;
  return done(plugin);
}

function switchModule(state: State, id: string, on: boolean): PlatformAnswer {
  const module = modulesOf(state).find((one) => one.id === id);
  if (!module) return refuse(404, 'not_found', 'There is no such module or plugin here.');
  if (!on && module.lock) return refuse(409, 'always_on', module.lock.sentence);
  switchIn(state.boot, id, on);
  return done(modulesOf(state).find((one) => one.id === id));
}

/** Answers a call to `/api/v1/platform/<path>`. */
export function answerPlatform(state: State, method: string, path: string, body: unknown): PlatformAnswer {
  const { platform } = state;
  if (state.platformFails) return refuse(503, 'unavailable', 'The server is busy. Try again in a moment.');
  const [list, id = '', ...rest] = path.split('/');
  const part = rest.join('/');
  if (method === 'GET' && list === 'modules') return done(modulesOf(state));
  const isOwner = state.boot.session !== 'account' || state.boot.member?.role === 'owner';
  if (method === 'GET') {
    endChecks(platform);
    return done(isOwner ? platform.plugins : platform.plugins.map(withoutValues));
  }
  if (!isOwner) return refuse(403, 'forbidden', 'Only an owner of the workspace can change this.');
  if (state.changesFail) return refuse(503, 'no_sealing_key', state.changesFail);
  if (list === 'modules') return switchModule(state, id, (body as { on: boolean }).on);
  const plugin = platform.plugins.find((one) => one.id === id);
  if (!plugin) return refuse(404, 'not_found', 'There is no such module or plugin here.');
  return changePlugin(platform, plugin, `${method} ${part}`, body);
}
