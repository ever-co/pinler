// SPDX-License-Identifier: Apache-2.0
// The submissions report for print: every entry with its state and dates, made to be printed or saved as PDF.
import { ErrorMessage, Link, PrintButton, Report } from '@ever-pinler/kit-ui';
import { query } from '@ever-pinler/runtime-data';
import { useParams } from '@solidjs/router';
import { Show } from 'solid-js';
import { reportTitle } from './labels.ts';
import { everyReportLine, keyOf, readProfile, readSummary } from './parts.tsx';
import { ReportBody } from './report-body.tsx';
import { text } from './texts/texts.ts';

export default function PrintReport() {
  const params = useParams<{ project: string }>();
  const project = () => params.project ?? '';
  const profile = readProfile(project);
  const summary = readSummary(project);
  const report = query(() => ({
    key: keyOf(project(), 'report'),
    read: async (signal) => ({ lines: await everyReportLine(project(), signal), readAt: Date.now() }),
  }));
  const hasLines = () => (report.data()?.lines.length ?? 0) > 0;
  const back = () => `/projects/${encodeURIComponent(project())}/submissions`;
  return (
    <Report
      actions={
        <>
          <Link href={back()}>{text('reportBack')}</Link>
          <PrintButton disabled={!hasLines()} />
        </>
      }
    >
      <h1>{reportTitle(profile.data()?.name)}</h1>
      <ErrorMessage error={report.error() ?? profile.error() ?? summary.error()} />
      <Show when={report.loading()}>
        <p role="status">{text('loadingReport')}</p>
      </Show>
      <Show when={report.data()?.lines.length === 0}>
        <p>{text('noReportYet')}</p>
      </Show>
      <Show when={hasLines() ? report.data() : undefined}>
        {(read) => <ReportBody lines={read().lines} readAt={read().readAt} ownSite={summary.data()?.ownSite} />}
      </Show>
    </Report>
  );
}
