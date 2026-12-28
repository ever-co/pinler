// SPDX-License-Identifier: Apache-2.0
import type { AccountForm, FormField } from '@ever-pinler/runtime-api-client/platform';
import { describe, expect, test } from 'vitest';
import { accountChanges, draftOf, setsThatAreEnough, settingsOf } from './form-values.ts';

const form: FormField[] = [
  { name: 'sender', label: 'Sender', type: 'text', required: true },
  { name: 'footer', label: 'Footer', type: 'textarea', required: false },
  { name: 'limit', label: 'Mails a day', type: 'number', required: false },
  { name: 'digest', label: 'One mail a day', type: 'switch', required: false },
  { name: 'market', label: 'Market', type: 'select', required: false, choices: [{ value: 'US', label: 'United States' }] },
];

describe('settings', () => {
  test('stand in the fields as texts, and switches as on or off', () => {
    const settings = { sender: 'Mara', limit: 0, digest: true, market: null };
    expect(draftOf(form, settings)).toEqual({ sender: 'Mara', footer: '', limit: '0', digest: true, market: '' });
    expect(draftOf(form, {}).digest).toBe(false);
  });

  test('go back as they were, without what is empty', () => {
    const settings = { sender: 'Mara', limit: 0, digest: false };
    expect(settingsOf(form, draftOf(form, settings))).toEqual(settings);
  });

  test('keep what a person typed, spaces as well', () => {
    expect(settingsOf(form, { ...draftOf(form, {}), footer: ' Bye \n', limit: '2.5' })).toEqual({
      footer: ' Bye \n',
      limit: 2.5,
      digest: false,
    });
  });
});

const fields: AccountForm = {
  fields: [
    { name: 'site', label: 'Address of the site', secret: false, required: true },
    { name: 'token', label: 'Access token', secret: true, required: false },
    { name: 'client', label: 'Client id', secret: true, required: false },
    { name: 'secret', label: 'Client secret', secret: true, required: false },
  ],
  anyOf: [['token'], ['client', 'secret']],
};

function entered(values: Record<string, string>): FormData {
  const data = new FormData();
  for (const [name, value] of Object.entries(values)) data.set(name, value);
  return data;
}

describe('an account', () => {
  const account = { filled: ['site', 'token'], shown: { site: 'https://example.com' }, savedAt: '2026-12-14T08:00:00Z' };

  test('sends only what a person changed, and never an empty secret', () => {
    const untouched = entered({ site: 'https://example.com ', token: '', client: '', secret: '' });
    expect(accountChanges(fields, account, untouched)).toEqual({});
    const changed = entered({ site: 'https://shop.example.com', token: ' spaces count ', client: '', secret: '' });
    expect(accountChanges(fields, account, changed)).toEqual({
      site: 'https://shop.example.com',
      token: ' spaces count ',
    });
  });

  test('empties a value that is no secret, and only one that was there', () => {
    expect(accountChanges(fields, account, entered({ site: ' ' }))).toEqual({ site: null });
    expect(accountChanges(fields, null, entered({ site: '' }))).toEqual({});
  });

  test('names the sets that are enough, when there is a choice', () => {
    expect(setsThatAreEnough(fields)).toEqual(['Access token', 'Client id and Client secret']);
    expect(setsThatAreEnough({ ...fields, anyOf: [['token']] })).toEqual([]);
    expect(setsThatAreEnough({ ...fields, anyOf: [] })).toEqual([]);
  });
});
