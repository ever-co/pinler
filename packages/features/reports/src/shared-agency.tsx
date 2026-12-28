// SPDX-License-Identifier: Apache-2.0
// The agency report as someone without an account reads it, from the link its agency sent them. The token after `#` is
// the only credential, and it opens the counts of the sources chosen for this link and nothing else.
import { type ReadShared, SharedPage } from '@ever-pinler/contract-feature/view';
import { Report } from '@ever-pinler/kit-ui';
import type { AgencyCoverage } from '@ever-pinler/runtime-api-client/api';
import { useParams } from '@solidjs/router';
import { agencyLinkShape } from './agency.ts';
import { AgencySummary } from './agency-summary.tsx';
import { text } from './texts/texts.ts';

const addressOf = (report: string, limit: number, offset: number) =>
  `/api/v1/shared/agency-reports/${encodeURIComponent(report)}?limit=${limit}&offset=${offset}`;

function SharedContent(props: { report: string; read: ReadShared }) {
  return (
    <Report>
      <AgencySummary
        name={['agency-shared-summary', props.report]}
        read={(limit, offset, signal) => props.read<AgencyCoverage>(addressOf(props.report, limit, offset), signal)}
        gone={text('sharedAgencyGone')}
        isWholePage
        heading={(title) => <h1>{title ?? text('sharedAgency')}</h1>}
      />
    </Report>
  );
}

export default function SharedAgency() {
  const params = useParams<{ report: string }>();
  const refused = (
    <Report>
      <h1>{text('sharedAgency')}</h1>
      <p role="alert">{text('incompleteAgencyLink')}</p>
    </Report>
  );
  return (
    <SharedPage shape={agencyLinkShape} refused={refused}>
      {(read) => <SharedContent report={params.report ?? ''} read={read} />}
    </SharedPage>
  );
}
