import type { RankEvidence } from '@ever-pinler/plugin-sdk';

export interface DashboardRank {
  providerId: string;
  series: string;
  keyword: string;
  samples: number;
  rankedSamples: number;
  bestPosition: number | null;
  latestPosition: number | null;
  latestEvidence?: RankEvidence;
}

export function rankLabel(rank: DashboardRank) {
  if (rank.latestPosition !== null) return 'Position ' + rank.latestPosition;
  const evidence = rank.latestEvidence;
  switch (evidence?.status) {
    case 'found-without-position': return 'Site listed without a position';
    case 'outside-observed': return 'Absent from ' + evidence.returned + ' inspected ' + (evidence.returned === 1 ? 'result' : 'results');
    case 'empty-results': return 'No organic results returned';
    case 'partial-results': return 'Partial organic results';
    default: return 'Position unknown';
  }
}

export function rankEvidencePath(evidence: RankEvidence) {
  return 'runs/' + evidence.runId + '#run-' + evidence.runId + '-observation-' + evidence.index;
}
