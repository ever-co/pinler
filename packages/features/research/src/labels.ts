// SPDX-License-Identifier: Apache-2.0
// What the research screens make of the answers of the server: the input of a form, the name of a run, how long it took
// and what it cost.
import type { ConnectionsInputField, ConnectionsProvider, Cost, Run, RunStatus, WatchKind } from '@ever-pinler/runtime-api-client/api';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';

/** The values of a form as typed, by the name of their field. */
export type Values = Readonly<Record<string, string>>;

/** What a request of a run sends as its input, or why it cannot be sent yet. */
export type Input = { kind: 'ready'; input: Record<string, unknown> } | { kind: 'missing' } | { kind: 'broken' };

/** The suppliers of research, those that can run first, each in its order. */
export function suppliersOf(providers: readonly ConnectionsProvider[]): ConnectionsProvider[] {
  const research = providers.filter((provider) => provider.kind === 'research' && provider.capabilities.length > 0);
  return [...research.filter((provider) => provider.configured), ...research.filter((provider) => !provider.configured)];
}

/** The fields of an operation, or none when the supplier describes no form for it. */
export function fieldsOf(provider: ConnectionsProvider | undefined, capability: string): readonly ConnectionsInputField[] | undefined {
  return provider?.operations[capability]?.fields;
}

/** The input of a described form: the filled values, trimmed, numbers as numbers and switches as yes or no. */
function inputOfFields(fields: readonly ConnectionsInputField[], values: Values): Input {
  const input: Record<string, unknown> = {};
  for (const field of fields) {
    const value = (values[field.name] ?? '').trim();
    if (!value) {
      if (field.required) return { kind: 'missing' };
      continue;
    }
    if (field.type === 'number') {
      const number = Number(value);
      if (!Number.isFinite(number)) return { kind: 'broken' };
      input[field.name] = number;
    } else if (field.type === 'switch') {
      input[field.name] = value === 'on';
    } else {
      input[field.name] = value;
    }
  }
  return { kind: 'ready', input };
}

/** The input of a supplier without a described form: one JSON object, as the old screen took it. */
function inputOfText(text: string): Input {
  try {
    const parsed: unknown = JSON.parse(text.trim() || '{}');
    const isObject = parsed !== null && typeof parsed === 'object' && !Array.isArray(parsed);
    return isObject ? { kind: 'ready', input: parsed as Record<string, unknown> } : { kind: 'broken' };
  } catch {
    return { kind: 'broken' };
  }
}

/** The name the free text of an operation without a described form goes under. */
export const rawName = 'raw';

export function inputOf(fields: readonly ConnectionsInputField[] | undefined, values: Values): Input {
  if (fields) return inputOfFields(fields, values);
  return inputOfText(values[rawName] ?? '');
}

/** The values of a form as an earlier run sent them, so "Run again" opens the same request. */
export function valuesOf(fields: readonly ConnectionsInputField[] | undefined, input: Readonly<Record<string, unknown>>): Record<string, string> {
  if (!fields) return { [rawName]: JSON.stringify(input, null, 2) };
  const values: Record<string, string> = {};
  for (const field of fields) {
    const value = input[field.name];
    if (typeof value === 'boolean') values[field.name] = value ? 'on' : '';
    else if (typeof value === 'string' || typeof value === 'number') values[field.name] = String(value);
  }
  return values;
}

/** True when a value of the fields that import saved evidence is filled: such a run is a snapshot, never repeated. */
export function isSnapshot(provider: ConnectionsProvider | undefined, capability: string, values: Values): boolean {
  const sampleFields = provider?.operations[capability]?.sampleFields ?? [];
  return sampleFields.some((name) => (values[name] ?? '').trim() !== '');
}

/** The kind a saved check of an operation takes unless the person picks another, as the old screen chose it. */
const kindOfOperation: Readonly<Record<string, WatchKind>> = {
  audit: 'page',
  keywords: 'keyword',
  rank: 'keyword',
  'local-grid': 'keyword',
  answers: 'prompt',
  'market-sources': 'keyword',
  'market-history': 'domain',
  backlinks: 'domain',
  domain: 'domain',
};

export function watchKindOf(capability: string): WatchKind {
  return kindOfOperation[capability] ?? 'custom';
}

/** The members of an input a run is named by, in the order a person reads them. */
const namingMembers = ['keyword', 'term', 'query', 'prompt', 'question', 'url', 'domain', 'target', 'name'];

/** What a run looked at, in a few words: the main value of its input, else its first text. */
export function subjectOf(input: Readonly<Record<string, unknown>>): string | undefined {
  const texts = Object.entries(input).filter(([, value]) => typeof value === 'string' && value.trim() !== '');
  const named = namingMembers.map((name) => texts.find(([member]) => member === name)).find((entry) => entry !== undefined);
  const chosen = named ?? texts[0];
  return chosen ? String(chosen[1]).trim() : undefined;
}

/** A run that has not ended yet, so its page reads it again. */
export const isWorking = (status: RunStatus) => status === 'queued' || status === 'running';

/** What a run cost at the supplier, or a dash when the supplier reported nothing. */
export function costText(cost: Cost | null): string {
  if (!cost) return '—';
  return `${inBrowserLanguage.number(cost.amount, { minimumFractionDigits: 2, maximumFractionDigits: 4 })} ${cost.currency}`;
}

/** How long a run took, in the largest unit that reads well. */
export function durationOf(run: Pick<Run, 'createdAt' | 'completedAt'>): string | undefined {
  if (!run.completedAt) return undefined;
  const seconds = Math.max(0, Math.round((Date.parse(run.completedAt) - Date.parse(run.createdAt)) / 1000));
  if (!Number.isFinite(seconds)) return undefined;
  const unit = (value: number, name: 'second' | 'minute' | 'hour') =>
    inBrowserLanguage.number(value, { style: 'unit', unit: name, unitDisplay: 'long' });
  if (seconds < 60) return unit(seconds, 'second');
  if (seconds < 3600) return unit(Math.round(seconds / 60), 'minute');
  return unit(Math.round(seconds / 360) / 10, 'hour');
}
