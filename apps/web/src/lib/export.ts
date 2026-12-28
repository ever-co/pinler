import type { Run } from './models';
import type { OutreachReportLine } from './outreach';
import type { SubmissionReportLine } from './submissions';

function csvCell(value: string | number | null | undefined) {
  let text = value == null ? '' : String(value);
  if (typeof value === 'string' && (/^[\s\uFEFF]*[=+@\-＝＋＠－]/u.test(text) || /^[\t\r\n]/u.test(text))) {
    text = "'" + text;
  }
  return '"' + text.replaceAll('"', '""') + '"';
}

export type CsvRow = (string | number | null | undefined)[];

// The byte order mark lets spreadsheet apps read accents, and every cell is quoted and kept from running as a formula.
export function toCsv(rows: CsvRow[]) {
  return '\uFEFF' + rows.map((row) => row.map(csvCell).join(',')).join('\r\n') + '\r\n';
}

export function observationCsv(run: Pick<Run, 'id' | 'providerId' | 'capability' | 'createdAt' | 'observations'>) {
  const columns = [
    'run_id',
    'provider',
    'operation',
    'started_at',
    'evidence_number',
    'kind',
    'label',
    'value',
    'source_url',
    'details_json'
  ];
  const rows: CsvRow[] = [columns];
  for (const [index, observation] of run.observations.entries()) {
    rows.push([
      run.id,
      run.providerId,
      run.capability,
      run.createdAt,
      index + 1,
      observation.kind,
      observation.label,
      observation.value,
      observation.url,
      observation.details ? JSON.stringify(observation.details) : ''
    ]);
  }
  return toCsv(rows);
}

// How a live listing links to the product: with a link search engines follow, one they may skip, or none.
function linkLabel(link: SubmissionReportLine['link']) {
  if (!link) return null;
  if (!link.found) return 'none';
  if (link.followed) return 'followed';
  return 'not followed';
}

function yesOrNo(value: boolean | null) {
  if (value === null) return null;
  if (value) return 'yes';
  return 'no';
}

export function submissionReportCsv(lines: SubmissionReportLine[]) {
  const columns = [
    'destination',
    'destination_kind',
    'method',
    'state',
    'sent_by',
    'address',
    'prepared_at',
    'first_sent_at',
    'state_since',
    'last_checked_at',
    'destination_id',
    'submission_id',
    'link_to_product',
    'page_indexable'
  ];
  const rows: CsvRow[] = [columns];
  for (const line of lines) {
    rows.push([
      line.destination ?? line.destinationId,
      line.destinationKind,
      line.method,
      line.state.replaceAll('_', ' '),
      line.route,
      line.address,
      line.preparedAt,
      line.sentAt,
      line.stateSince,
      line.lastCheckedAt,
      line.destinationId,
      line.submissionId,
      linkLabel(line.link),
      yesOrNo(line.indexable)
    ]);
  }
  return toCsv(rows);
}

export function outreachReportCsv(lines: OutreachReportLine[]) {
  const columns = [
    'page',
    'title',
    'recipient',
    'state',
    'sent_at',
    'follow_ups_sent',
    'last_reply_at',
    'placement_url',
    'placement_checked_at',
    'placement_problem',
    'updated_at',
    'thread_id'
  ];
  const rows: CsvRow[] = [columns];
  for (const line of lines) {
    rows.push([
      line.page,
      line.title,
      line.recipient,
      line.state.replaceAll('-', ' '),
      line.sentAt,
      line.followUpsSent,
      line.lastReplyAt,
      line.placementUrl,
      line.placementCheckedAt,
      line.placementProblem,
      line.updatedAt,
      line.threadId
    ]);
  }
  return toCsv(rows);
}

export function downloadFile(filename: string, data: string, mediaType: string) {
  const url = URL.createObjectURL(new Blob([data], { type: mediaType }));
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
