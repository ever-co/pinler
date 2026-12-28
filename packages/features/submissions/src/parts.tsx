// SPDX-License-Identifier: Apache-2.0
import { ApiError } from '@ever-pinler/runtime-api-client';
import {
  getProductProfile,
  getSubmissionReport,
  getSubmissionSummary,
  listSubmissions,
  type ProductProfile,
  type Submission,
  type SubmissionReportLine,
} from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { safeUrl } from '@ever-pinler/runtime-strings';
import { Status } from '@ever-pinler/kit-ui';
import type { JSX } from '@solidjs/web';
import { Show } from 'solid-js';
import { type SubmissionState, stateLabel } from './labels.ts';

/** The name every read of this section begins with, so one change marks all of them old. */
export const keyOf = (project: string, ...rest: readonly unknown[]) => ['submissions', project, ...rest] as const;

/** The profile of the project's product, or null while none is saved. */
export function readProfile(project: () => string) {
  return query(() => ({
    key: keyOf(project(), 'profile'),
    read: async (signal): Promise<ProductProfile | null> => {
      try {
        return await getProductProfile({ path: { id: project() }, signal });
      } catch (error) {
        if (error instanceof ApiError && error.status === 404) return null;
        throw error;
      }
    },
  }));
}

export function readSummary(project: () => string) {
  return query(() => ({
    key: keyOf(project(), 'summary'),
    read: (signal) => getSubmissionSummary({ path: { id: project() }, signal }),
  }));
}

const pageSize = 100;

/** Every entry of a project, read page by page. */
async function everyEntry(project: string, signal: AbortSignal) {
  const entries: Submission[] = [];
  for (;;) {
    const page = await listSubmissions({ path: { id: project }, query: { limit: pageSize, offset: entries.length }, signal });
    entries.push(...page);
    if (page.length < pageSize) return entries;
  }
}

/** Every line of the report of a project, read page by page. */
export async function everyReportLine(project: string, signal?: AbortSignal) {
  const lines: SubmissionReportLine[] = [];
  for (;;) {
    const input = { path: { id: project }, query: { limit: pageSize, offset: lines.length } };
    const page = await getSubmissionReport(signal ? { ...input, signal } : input);
    lines.push(...page);
    if (page.length < pageSize) return lines;
  }
}

export function readEntries(project: () => string) {
  return query(() => ({ key: keyOf(project(), 'entries'), read: (signal) => everyEntry(project(), signal) }));
}

/** The address of one entry. */
export const entryAddress = (base: string, id: string) => `${base}/submissions/entries/${encodeURIComponent(id)}`;

const stateColours: Partial<Record<SubmissionState, string>> = {
  listed: 'completed',
  accepted: 'completed',
  approved: 'ready',
  sending: 'running',
  draft: 'queued',
  sent: 'queued',
  needs_you: 'queued',
  uncertain: 'queued',
  declined: 'failed',
  failed: 'failed',
  removed: 'failed',
};

/** The state of an entry with a dot in its colour. */
export function EntryState(props: { state: SubmissionState }) {
  return <Status status={stateColours[props.state] ?? props.state} label={stateLabel(props.state)} />;
}

/** A link to another site, opened beside the app. Draws only its words for an address that is no web page. */
export function OutLink(props: { href: string | null | undefined; children: JSX.Element }) {
  return (
    <Show when={safeUrl(props.href ?? undefined)} fallback={props.children}>
      {(address) => (
        <a class="text-link" href={address()} target="_blank" rel="noopener noreferrer">
          {props.children}
        </a>
      )}
    </Show>
  );
}

/** What was picked for an entry, for somebody who may not pick. */
export function Picked(props: { label: string; value: string | null | undefined }) {
  return (
    <Show when={props.value}>
      {(value) => (
        <dl class="metadata">
          <div>
            <dt>{props.label}</dt>
            <dd>{value()}</dd>
          </div>
        </dl>
      )}
    </Show>
  );
}

const place = '\u0000';

/** A sentence of the catalogue with a part of the page, such as a link, at its place. */
export function Sentence(props: { words: (place: string) => string; children: JSX.Element }) {
  const parts = () => props.words(place).split(place);
  return (
    <>
      {parts()[0]}
      {props.children}
      {parts()[1]}
    </>
  );
}
