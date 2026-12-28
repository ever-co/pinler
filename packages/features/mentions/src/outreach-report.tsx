// SPDX-License-Identifier: Apache-2.0
// The outreach report for print: every thread with where it stands, made to be printed or saved as PDF.
import { sharedKeys } from '@ever-pinler/contract-feature';
import { AddressCell, CellNote, ErrorMessage, Link, PrintButton, Report, ReportCounts } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { getProductProfile, type OutreachReportLine, type ProductProfile } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { safeUrl } from '@ever-pinler/runtime-strings';
import { useParams } from '@solidjs/router';
import { For, Show } from 'solid-js';
import { keys } from './keys.ts';
import { dayOf } from './lines.ts';
import { everyReportLine, outreachReportCounts, outreachReportTitle, threadStateLabel } from './outreach.ts';
import { text } from './texts/texts.ts';

const notSaved = 404;

/** The profile of the product, or nothing while none is saved. */
async function readProfile(project: string, signal: AbortSignal): Promise<ProductProfile | null> {
  try {
    return await getProductProfile({ path: { id: project }, signal });
  } catch (error) {
    if (error instanceof ApiError && error.status === notSaved) return null;
    throw error;
  }
}

const dayOr = (moment: string | null, missing: string) => (moment ? dayOf(moment) : missing);

function ReportRow(props: { line: OutreachReportLine }) {
  const name = () => props.line.title ?? props.line.host;
  return (
    <tr>
      <AddressCell>
        <Show when={safeUrl(props.line.page)} fallback={name()}>
          {(page) => <a href={page()}>{name()}</a>}
        </Show>
      </AddressCell>
      <td>{props.line.recipient ?? text('unknown')}</td>
      <td>{threadStateLabel(props.line.state)}</td>
      <td>{dayOr(props.line.sentAt, text('unknown'))}</td>
      <td>{props.line.followUpsSent}</td>
      <td>{dayOr(props.line.lastReplyAt, text('noReply'))}</td>
      <AddressCell>
        <Show when={safeUrl(props.line.placementUrl ?? undefined)} fallback={text('noPlacement')}>
          {(placement) => <a href={placement()}>{placement()}</a>}
        </Show>
        <Show when={props.line.placementProblem}>{(problem) => <CellNote>{problem()}</CellNote>}</Show>
      </AddressCell>
    </tr>
  );
}

const columns = ['page', 'sentTo', 'state', 'sent', 'followUps', 'lastReply', 'placement'] as const;

function ReportBody(props: { lines: readonly OutreachReportLine[]; readAt: number }) {
  const counts = () => outreachReportCounts(props.lines).map(({ state, count }) => ({ id: state, label: threadStateLabel(state), count }));
  return (
    <>
      <p class="muted">{text('generated', { threads: text('threads', { count: props.lines.length }), day: dayOf(props.readAt) })}</p>
      <ReportCounts label={text('threadsByState')} counts={counts()} />
      <div class="table-scroll">
        <table aria-label={text('outreachThreads')}>
          <thead>
            <tr>
              <For each={columns}>{(column) => <th>{text(`column.${column}`)}</th>}</For>
            </tr>
          </thead>
          <tbody>
            <For each={props.lines}>{(line) => <ReportRow line={line} />}</For>
          </tbody>
        </table>
      </div>
    </>
  );
}

export default function OutreachReport() {
  const params = useParams<{ project: string }>();
  const project = () => params.project ?? '';
  const profile = query(() => ({ key: [sharedKeys.productProfile, project()], read: (signal) => readProfile(project(), signal) }));
  const report = query(() => ({
    key: keys.report(project()),
    read: async (signal) => ({ lines: await everyReportLine(project(), signal), readAt: Date.now() }),
  }));
  const withLines = () => {
    const read = report.data();
    return read && read.lines.length > 0 ? read : undefined;
  };
  return (
    <Report
      actions={
        <>
          <Link href={`/projects/${encodeURIComponent(project())}/mentions`}>{text('backToMentions')}</Link>
          <PrintButton disabled={!withLines()} />
        </>
      }
    >
      <h1>{outreachReportTitle(profile.data()?.name)}</h1>
      <ErrorMessage error={report.error() ?? profile.error()} />
      <Show when={report.loading()}>
        <p role="status">{text('loadingReport')}</p>
      </Show>
      <Show when={report.data()?.lines.length === 0}>
        <p>{text('noThreads')}</p>
      </Show>
      <Show when={withLines()}>{(read) => <ReportBody lines={read().lines} readAt={read().readAt} />}</Show>
    </Report>
  );
}
