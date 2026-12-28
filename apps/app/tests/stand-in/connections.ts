// SPDX-License-Identifier: Apache-2.0
// The providers of the stand-in workspace: a research supplier that needs no key, one that needs a key and has none, a
// source of visits with a site and a key, the code host whose row submissions draws, and a writing model the operator
// set up. A key goes in and never comes back; the source of visits refuses every key that ends in "-wrong".
import type {
  ConnectionsCheck,
  ConnectionsCredentialField,
  ConnectionsOperation,
  ConnectionsProvider,
  ConnectionsProviderSettings,
} from '@ever-pinler/runtime-api-client/api';

interface Kept {
  provider: ConnectionsProvider;
  /** The values that are no secret, and the secrets, by name. */
  saved: Record<string, string>;
  savedAt: string | null;
  check: ConnectionsCheck;
  usesOperatorsAccount: boolean;
}

export interface ConnectionsState {
  providers: Kept[];
}

interface Found {
  status: number;
  value: unknown;
}

const path = /^\/api\/v1\/providers(?:\/([^/]+)\/(settings|check))?$/;
const savedAt = '2026-12-20T09:30:00.000Z';

export const isConnectionsAddress = (pathname: string) => path.test(pathname);

const field = (name: string, label: string, secret: boolean, required = true): ConnectionsCredentialField => ({
  name,
  label,
  secret,
  ...(required ? { required } : {}),
});

function provider(made: Partial<ConnectionsProvider> & Pick<ConnectionsProvider, 'id' | 'name' | 'kind'>): ConnectionsProvider {
  return { summary: '', configured: false, enabled: true, capabilities: [], credentialFields: [], operations: {}, ...made };
}

const keep = (made: ConnectionsProvider, saved: Record<string, string> = {}, extra: Partial<Kept> = {}): Kept => ({
  provider: made,
  saved,
  savedAt: Object.keys(saved).length > 0 ? savedAt : null,
  check: { state: Object.keys(saved).length > 0 ? 'unchecked' : 'none' },
  usesOperatorsAccount: false,
  ...extra,
});

/** The form of the page audit: a field of each kind, and saved evidence to paste, which makes a run a snapshot. */
const auditOperation: ConnectionsOperation = {
  description: 'Reads a page and checks its title, its description, its words and its images.',
  sampleFields: ['sample'],
  fields: [
    { name: 'url', label: 'Page address', type: 'text', required: true, placeholder: 'https://example.com/page' },
    { name: 'pages', label: 'Pages to read', type: 'number', min: 1, max: 20 },
    { name: 'device', label: 'Device', type: 'select', options: ['desktop', 'mobile'] },
    { name: 'scripts', label: 'Run the scripts of the page', type: 'switch' },
    { name: 'sample', label: 'Saved evidence (JSON)', type: 'textarea' },
  ],
};

/** The providers of a new workspace. The audit describes one of its two operations, so the other takes plain JSON. */
export function createConnections(): ConnectionsState {
  const audit = provider({
    id: 'made-up-audit',
    name: 'Made-up audit',
    kind: 'research',
    configured: true,
    capabilities: ['audit', 'domain'],
    operations: { audit: auditOperation },
  });
  const keywords = provider({
    id: 'made-up-keywords',
    name: 'Made-up keywords',
    kind: 'research',
    capabilities: ['keywords', 'rank'],
    credentialFields: [field('login', 'Login', false), field('password', 'API password', true)],
  });
  const visits = provider({
    id: 'made-up-visits',
    name: 'Made-up visits',
    kind: 'site-data',
    summary: 'Visits of your site, read every day.',
    configured: true,
    credentialFields: [field('siteUrl', 'Site address', false), field('apiKey', 'API key', true)],
  });
  const code = provider({
    id: 'github',
    name: 'GitHub',
    kind: 'code',
    summary: 'Repositories and pull requests.',
    credentialFields: [field('token', 'Personal access token', true)],
  });
  const writer = provider({
    id: 'made-up-writer',
    name: 'Made-up writer',
    kind: 'writing',
    configured: true,
    credentialFields: [field('apiKey', 'API key', true)],
  });
  return {
    providers: [
      keep(audit),
      keep(keywords),
      keep(visits, { siteUrl: 'https://harbor-cafe.example.com', apiKey: 'made-up-key' }),
      keep(code),
      keep(writer, {}, { usesOperatorsAccount: true }),
    ],
  };
}

const notFound: Found = { status: 404, value: { status: 404, code: 'not_found', message: 'Provider was not found.' } };
const badRequest = (message: string): Found => ({ status: 400, value: { status: 400, code: 'bad_request', message } });

/** What a provider with all its fields still needs: this value in one of them stands for an account without a model. */
function lackOf(kept: Kept): string | undefined {
  return Object.values(kept.saved).includes('without-a-model') ? 'Name a model that searches.' : undefined;
}

function settingsOf(kept: Kept): ConnectionsProviderSettings {
  const fields = kept.provider.credentialFields;
  const plain = fields.filter(({ secret }) => !secret).map(({ name }) => name);
  const values = Object.fromEntries(Object.entries(kept.saved).filter(([name]) => plain.includes(name)));
  const lacks = lackOf(kept);
  return {
    providerId: kept.provider.id,
    enabled: kept.provider.enabled ?? true,
    configured: kept.provider.configured,
    ...(lacks && { lacks }),
    configuredAt: kept.savedAt,
    credentialFields: fields,
    storedKeys: Object.keys(kept.saved).sort(),
    values,
    storageAvailable: true,
    oauthAvailable: false,
    takesAccount: fields.length > 0,
    usesOperatorsAccount: kept.usesOperatorsAccount,
    check: (kept.provider.enabled ?? true) ? kept.check : { state: 'off' },
  };
}

function isComplete(kept: Kept) {
  const required = kept.provider.credentialFields.filter(({ required }) => required);
  return required.every(({ name }) => name in kept.saved);
}

const hasControl = (value: string) => [...value].some((letter) => letter < ' ' || letter === '\u007f');
const isFit = (value: string) => value.trim() !== '' && value.length <= 16384 && !hasControl(value);

interface Patch {
  enabled?: boolean;
  credentials?: Record<string, string | null>;
}

function patch(kept: Kept, body: Patch): Found {
  const changes = Object.entries(body.credentials ?? {});
  if (body.enabled === undefined && changes.length === 0) return badRequest('Provide an activation or credential change.');
  const known = kept.provider.credentialFields.map(({ name }) => name);
  const isWrong = ([name, value]: [string, string | null]) => !known.includes(name) || (value !== null && !isFit(value));
  if (changes.some(isWrong)) return badRequest('The credential changes contain an unsupported field or invalid value.');
  if (body.enabled !== undefined) kept.provider.enabled = body.enabled;
  if (changes.length > 0) {
    for (const [name, value] of changes) {
      if (value === null) delete kept.saved[name];
      else kept.saved[name] = value;
    }
    kept.savedAt = Object.keys(kept.saved).length > 0 ? savedAt : null;
    kept.check = { state: kept.savedAt ? 'unchecked' : 'none' };
  }
  kept.provider.configured = (kept.provider.enabled ?? true) && isComplete(kept) && !lackOf(kept);
  return { status: 200, value: settingsOf(kept) };
}

function check(kept: Kept): Found {
  if (!(kept.provider.enabled ?? true)) {
    const message = 'This provider is turned off for this workspace. Turn it on to check its keys.';
    return { status: 409, value: { status: 409, code: 'provider_off', message } };
  }
  if (Object.keys(kept.saved).length === 0) {
    const message = 'Save the keys of this provider before checking them.';
    return { status: 409, value: { status: 409, code: 'no_account', message } };
  }
  const isWrong = Object.values(kept.saved).some((value) => value.endsWith('-wrong'));
  const sentence = 'The service refused this API key. Copy it again from its settings.';
  kept.check = isWrong ? { state: 'refused', sentence } : { state: 'works' };
  return { status: 200, value: settingsOf(kept) };
}

/** What an operation of the providers page answers, or nothing for another address. */
export function answerConnections(state: ConnectionsState, method: string, pathname: string, body: unknown, isOwner: boolean): Found {
  const [, id, what] = path.exec(pathname) ?? [];
  if (!id) return { status: 200, value: state.providers.map(({ provider }) => provider) };
  const kept = state.providers.find(({ provider }) => provider.id === id);
  if (!kept) return notFound;
  if (method === 'GET' && what === 'settings') return { status: 200, value: settingsOf(kept) };
  if (!isOwner) {
    const message = 'Only an owner of this workspace can change its connections and keys.';
    return { status: 403, value: { status: 403, code: 'forbidden', message } };
  }
  if (method === 'PATCH' && what === 'settings') return patch(kept, body as Patch);
  if (method === 'DELETE' && what === 'settings') {
    kept.saved = {};
    kept.savedAt = null;
    kept.check = { state: 'none' };
    kept.provider.enabled = false;
    kept.provider.configured = false;
    return { status: 200, value: settingsOf(kept) };
  }
  if (method === 'POST' && what === 'check') return check(kept);
  return { status: 405, value: { status: 405, code: 'method_not_allowed', message: 'Unknown operation.' } };
}
