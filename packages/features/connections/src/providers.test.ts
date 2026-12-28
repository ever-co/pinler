// SPDX-License-Identifier: Apache-2.0
import type { ConnectionsCredentialField, ConnectionsProvider, ConnectionsProviderSettings } from '@ever-pinler/runtime-api-client/api';
import { expect, test } from 'vitest';
import { canDisconnect, changedCredentials, groupsOf, noteOf, statusOf } from './providers.ts';

const provider = (id: string, kind: ConnectionsProvider['kind']): ConnectionsProvider => ({
  id,
  name: id,
  kind,
  summary: '',
  configured: false,
  enabled: true,
  capabilities: [],
  credentialFields: [],
  operations: {},
});

test('the providers stand by what they are for, without the rows another feature draws', () => {
  const list = [provider('visits', 'site-data'), provider('github', 'code'), provider('keywords', 'research'), provider('search', 'site-data')];
  const groups = groupsOf(list, new Set(['github']));
  expect(groups.map(({ kind, providers }) => [kind, providers.map(({ id }) => id)])).toEqual([
    ['research', ['keywords']],
    ['site-data', ['visits', 'search']],
  ]);
});

test('a provider is disabled, ready or needs its setup', () => {
  expect(statusOf({ enabled: false, configured: true })).toBe('disabled');
  expect(statusOf({ enabled: true, configured: true })).toBe('ready');
  expect(statusOf({ enabled: true, configured: false })).toBe('setupRequired');
});

const fields: ConnectionsCredentialField[] = [
  { name: 'siteUrl', label: 'Site address', secret: false, required: true },
  { name: 'apiKey', label: 'API key', secret: true, required: true },
  { name: 'region', label: 'Region', secret: false },
];

test('a save sends every typed secret and only the other values that changed', () => {
  const typed: Record<string, string> = { siteUrl: ' https://stats.example.com ', apiKey: ' key ', region: '' };
  const saved = { siteUrl: 'https://stats.example.com' };
  expect(changedCredentials(fields, saved, (name) => typed[name] ?? '')).toEqual({ apiKey: ' key ' });
  const blank: Record<string, string> = { siteUrl: '   ', apiKey: '  ', region: 'eu' };
  expect(changedCredentials(fields, saved, (name) => blank[name] ?? '')).toEqual({ region: 'eu' });
});

test('the note beside a field says whether its secret is saved, or whether it is needed', () => {
  expect(noteOf(fields[1]!, ['apiKey'])).toBe('secretSaved');
  expect(noteOf(fields[1]!, [])).toBe('required');
  expect(noteOf(fields[0]!, ['siteUrl'])).toBe('required');
  expect(noteOf(fields[2]!, [])).toBe('optional');
});

const settings = (made: Partial<ConnectionsProviderSettings>): ConnectionsProviderSettings => ({
  providerId: 'visits',
  enabled: true,
  configured: false,
  configuredAt: null,
  credentialFields: fields,
  storedKeys: [],
  values: {},
  storageAvailable: true,
  oauthAvailable: false,
  takesAccount: true,
  usesOperatorsAccount: false,
  check: { state: 'none' },
  ...made,
});

test('only saved keys, or a provider set up by its fields, can be disconnected, and only where keys can be kept', () => {
  expect(canDisconnect(settings({}))).toBe(false);
  expect(canDisconnect(settings({ storedKeys: ['apiKey'] }))).toBe(true);
  expect(canDisconnect(settings({ configured: true }))).toBe(true);
  expect(canDisconnect(settings({ configured: true, enabled: false }))).toBe(false);
  expect(canDisconnect(settings({ storedKeys: ['apiKey'], storageAvailable: false }))).toBe(false);
});
