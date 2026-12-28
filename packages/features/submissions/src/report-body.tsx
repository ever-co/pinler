// SPDX-License-Identifier: Apache-2.0
// The report of every entry, the same on the page for print and on the page a shared link opens.
import { AddressCell, CellNote, ReportCounts, ReportSection } from '@ever-pinler/kit-ui';
import type { OwnSiteFigures, SubmissionReportLine } from '@ever-pinler/runtime-api-client/api';
import { safeUrl } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import { displayDate, listingFacts, reportCounts, reportSiteNotes, sentByLabel, stateLabel } from './labels.ts';
import { text } from './texts/texts.ts';

/** A date of the report, or the word that stands for a missing one. */
const dateOr = (value: string | null, missing: string) => (value ? displayDate(value) : missing);

// Left out until the site has a reading, so a report never asks its reader to measure anything.
function ReportSite(props: { figures: OwnSiteFigures | null | undefined }) {
  const notes = () => (props.figures ? reportSiteNotes(props.figures) : []);
  return (
    <Show when={notes().length > 0}>
      <ReportSection id="report-site" title={text('productSite')}>
        <For each={notes()}>{(note) => <p>{note}</p>}</For>
      </ReportSection>
    </Show>
  );
}

function ReportRow(props: { line: SubmissionReportLine }) {
  const address = () => safeUrl(props.line.address ?? undefined);
  const facts = () => listingFacts(props.line);
  return (
    <tr>
      <td>{props.line.destination ?? props.line.destinationId}</td>
      <td>
        {stateLabel(props.line.state)}
        <Show when={facts().length > 0}>
          <CellNote>{facts().join(' · ')}</CellNote>
        </Show>
      </td>
      <td>{sentByLabel(props.line.route)}</td>
      <td>{dateOr(props.line.sentAt, text('notSent'))}</td>
      <td>{dateOr(props.line.stateSince, text('unknown'))}</td>
      <td>{dateOr(props.line.lastCheckedAt, text('never'))}</td>
      <AddressCell>
        <Show when={address()} fallback={text('noAddress')}>
          {(found) => <a href={found()}>{found()}</a>}
        </Show>
      </AddressCell>
    </tr>
  );
}

/** The counts, the figures of the product's site and one line per entry, as read at `readAt`. */
export function ReportBody(props: { lines: readonly SubmissionReportLine[]; readAt: number; ownSite: OwnSiteFigures | null | undefined }) {
  const counts = () =>
    reportCounts(props.lines).map((item) => ({ id: item.state, label: stateLabel(item.state), count: item.count }));
  const generated = () => displayDate(new Date(props.readAt).toISOString());
  return (
    <>
      <p class="muted">{text('generated', { entries: text('entries', { count: props.lines.length }), day: generated() })}</p>
      <ReportCounts label={text('entriesByState')} counts={counts()} />
      <ReportSite figures={props.ownSite} />
      <div class="table-scroll">
        <table aria-label={text('submissions')}>
          <thead>
            <tr>
              <th>{text('column.destination')}</th>
              <th>{text('column.state')}</th>
              <th>{text('column.sentBy')}</th>
              <th>{text('column.firstSent')}</th>
              <th>{text('column.since')}</th>
              <th>{text('column.checked')}</th>
              <th>{text('column.address')}</th>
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
