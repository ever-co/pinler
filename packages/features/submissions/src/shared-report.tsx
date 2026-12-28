// SPDX-License-Identifier: Apache-2.0
// The submissions report as someone outside the workspace reads it, from the link its owner sent them. The token after
// `#` is the only credential: no session, and nothing of the workspace beyond this report.
import { type ReadShared, SharedPage } from '@ever-pinler/contract-feature/view';
import { PrintButton, Report } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import type { SharedSubmissionReport } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { useParams } from '@solidjs/router';
import { createMemo, Show } from 'solid-js';
import { displayDate, reportShareShape, reportTitle } from './labels.ts';
import { ReportBody } from './report-body.tsx';
import { text } from './texts/texts.ts';

const pageSize = 200;

/** The address of one page of the shared report, for the reader of the shared page. */
const pageAddress = (project: string, offset: number) =>
  `/api/v1/shared/submission-reports/${encodeURIComponent(project)}?limit=${pageSize}&offset=${offset}`;

async function readReport(read: ReadShared, project: string, signal: AbortSignal) {
  const report = await read<SharedSubmissionReport>(pageAddress(project, 0), signal);
  let last = report.entries;
  while (last.length === pageSize) {
    const next = await read<SharedSubmissionReport>(pageAddress(project, report.entries.length), signal);
    last = next.entries;
    report.entries.push(...last);
  }
  return { report, readAt: Date.now() };
}

const notFound = 404;
const askedTooOften = 429;
const noAnswer = 0;

/** Why the report is not on the screen. The refusal of a server that was asked too often names the wait. */
function reasonOf(error: unknown): string {
  if (!(error instanceof ApiError)) return text('sharedNotLoaded');
  if (error.status === askedTooOften) return text('sharedHasToWait', { reason: error.message });
  return text(error.status === noAnswer ? 'sharedNoConnection' : 'sharedNotLoaded');
}

function SharedContent(props: { project: string; read: ReadShared }) {
  const shared = query(() => ({
    key: ['submissions-shared-report', props.project],
    read: (signal) => readReport(props.read, props.project, signal),
  }));
  // Only an answer that there is no such report ends the link. Every other failure says nothing about it.
  const isGone = () => {
    const error = shared.error();
    return error instanceof ApiError && error.status === notFound;
  };
  const shown = () => (isGone() ? undefined : shared.data());
  const lines = () => shown()?.report.entries ?? [];
  // It stays until the next answer, so whoever pressed the button with the keyboard is still on it.
  const failure = createMemo<unknown>((before) => {
    if (isGone()) return undefined;
    return shared.error() ?? (shared.loading() ? before : undefined);
  });
  return (
    <Report actions={<PrintButton disabled={lines().length === 0} />}>
      <h1>{reportTitle(shown()?.report.product.name)}</h1>
      <Show when={isGone()}>
        <p role="alert">{text('sharedUnavailable')}</p>
      </Show>
      <Show when={failure()}>
        {(error) => (
          <div class="notice error" role="alert">
            {reasonOf(error())}{' '}
            <button type="button" class="text-button" onClick={() => shared.readAgain()}>
              {text('loadSharedAgain')}
            </button>
          </div>
        )}
      </Show>
      <Show when={shared.loading()}>
        <p role="status">{text('openingShared')}</p>
      </Show>
      <Show when={shown()}>
        {(read) => (
          <>
            <p>{read().report.product.summary}</p>
            <Show when={read().report.entries.length > 0} fallback={<p>{text('noEntriesYet')}</p>}>
              <ReportBody lines={read().report.entries} readAt={read().readAt} ownSite={read().report.ownSite} />
            </Show>
            <p class="muted">{text('linkWorksUntil', { day: displayDate(read().report.expiresAt) })}</p>
          </>
        )}
      </Show>
    </Report>
  );
}

export default function SharedReport() {
  const params = useParams<{ project: string }>();
  const refused = (
    <Report>
      <h1>{reportTitle(undefined)}</h1>
      <p role="alert">{text('incompleteLink')}</p>
    </Report>
  );
  return (
    <SharedPage shape={reportShareShape} refused={refused}>
      {(read) => <SharedContent project={params.project ?? ''} read={read} />}
    </SharedPage>
  );
}
