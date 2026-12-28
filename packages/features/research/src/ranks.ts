// SPDX-License-Identifier: Apache-2.0
import type { OrganicRank } from '@ever-pinler/runtime-api-client/api';
import { findingId } from './findings.ts';
import { text } from './texts/texts.ts';

/** Where a keyword stands by its newest finding. A keyword without a position says how far the supplier looked. */
export function rankLabel({ latestPosition, latestEvidence }: Pick<OrganicRank, 'latestPosition' | 'latestEvidence'>): string {
  if (latestPosition !== null && latestPosition !== undefined) return text('position', { position: latestPosition });
  switch (latestEvidence.status) {
    case 'found-without-position':
      return text('foundWithoutPosition');
    case 'outside-observed':
      return text(latestEvidence.returned === 1 ? 'absentFromOne' : 'absentFromMany', { count: latestEvidence.returned ?? 0 });
    case 'empty-results':
      return text('noOrganicResults');
    case 'partial-results':
      return text('partialResults');
    default:
      return text('positionUnknown');
  }
}

/** The page of the finding a newest position stands on. */
export function rankHref(base: string, { latestEvidence }: Pick<OrganicRank, 'latestEvidence'>): string {
  return `${base}/runs/${latestEvidence.runId}#${findingId(latestEvidence.index + 1)}`;
}
