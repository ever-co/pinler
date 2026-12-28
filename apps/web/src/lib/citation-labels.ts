import type { CitationBucket } from '@ever-pinler/plugin-sdk';

export const citationLabels: Record<CitationBucket, string> = {
  'competing-no-owned': 'Competing citation, no project citation',
  'owned-cited': 'Project cited',
  'other-sources': 'Other sources only',
  'empty-list': 'Explicit empty list',
  'partial-list': 'Partial source list',
  'missing-list': 'Missing source list',
  unattributed: 'Unattributed or inconsistent evidence',
  'no-answer': 'No answer returned'
};
