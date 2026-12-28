export const citationBuckets = [
  'competing-no-owned', 'owned-cited', 'other-sources', 'empty-list',
  'partial-list', 'missing-list', 'unattributed', 'no-answer',
] as const;
export type CitationBucket = typeof citationBuckets[number];
export interface AgencyCoverage {
  version: 1;
  title: string;
  dataset: 'answer-citation-evidence';
  totalSources: number;
  limit: number;
  offset: number;
  coverage: Record<CitationBucket, number>;
  sources: { label: string; coverage: Record<CitationBucket, number> }[];
}

/** Declarative version-one reports can only read the host's scoped answer citation dataset. */
export interface ReportDefinition {
  version: 1;
  id: string;
  title: string;
  description: string;
  capability: 'answer-citation-evidence';
  groupBy: 'question' | 'question-engine';
  include: CitationBucket[];
}
export interface ReportEvidence {
  runId: string;
  answerIndex: number;
  coverageIndex: number | null;
  citationIndex: number | null;
  citationHost: string | null;
  engine: string | null;
  providerId: string;
  recordedAt: string;
  bucket: CitationBucket;
}
export interface ReportGroup {
  key: string;
  question: string;
  engine: string | null;
  samples: number;
  evidence: ReportEvidence[];
}
export interface ProjectReport {
  projectId: string;
  definition: ReportDefinition;
  coverage: Record<CitationBucket, number>;
  totalGroups: number;
  limit: number;
  offset: number;
  evidenceLimit: number;
  evidenceOffset: number;
  groups: ReportGroup[];
}
