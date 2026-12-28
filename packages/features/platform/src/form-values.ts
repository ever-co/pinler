// SPDX-License-Identifier: Apache-2.0
// Between what stands in the fields of a form and what the API takes.
import type { Account, AccountForm, FormField, Plugin, SaveAccount, SaveSettings } from '@ever-pinler/runtime-api-client/platform';
import { listWords } from '@ever-pinler/runtime-strings';

/** What stands in the fields: a switch is on or off, everything else is a text. */
export type Draft = Readonly<Record<string, string | boolean>>;
type Settings = SaveSettings['settings'];

function inField(field: FormField, value: Plugin['settings'][string] | undefined): string | boolean {
  if (field.type === 'switch') return value === true;
  if (value === undefined || value === null) return '';
  return String(value);
}

export function draftOf(form: readonly FormField[], settings: Plugin['settings']): Draft {
  return Object.fromEntries(form.map((field) => [field.name, inField(field, settings[field.name])]));
}

/** The settings to save. An empty field is left out, so its default holds again. */
export function settingsOf(form: readonly FormField[], draft: Draft): Settings {
  const settings: Settings = {};
  for (const { name, type } of form) {
    const value = draft[name];
    if (value === undefined || value === '') continue;
    settings[name] = type === 'number' ? Number(value) : value;
  }
  return settings;
}

type AccountChanges = SaveAccount['fields'];

/** The fields of an account a person filled in anew. An emptied one is `null`, and a saved secret stays as it is. */
export function accountChanges(form: AccountForm, account: Account | null, entered: FormData): AccountChanges {
  const changes: AccountChanges = {};
  for (const { name, secret } of form.fields) {
    const text = String(entered.get(name) ?? '');
    if (secret) {
      if (text) changes[name] = text;
      continue;
    }
    const value = text.trim();
    const before = account?.shown[name] ?? '';
    if (value !== before) changes[name] = value || null;
  }
  return changes;
}

/** The sets of fields that are each enough, in the words of their labels. One set alone needs no explanation. */
export function setsThatAreEnough(form: AccountForm): string[] {
  if (form.anyOf.length < 2) return [];
  const labels = new Map(form.fields.map(({ name, label }) => [name, label]));
  return form.anyOf.map((names) => listWords(names.map((name) => labels.get(name) ?? name)));
}
