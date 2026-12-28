export const windowKeys = ['baselineFrom', 'baselineTo', 'currentFrom', 'currentTo'] as const;
export type Windows = Record<(typeof windowKeys)[number], string>;

export interface SignalCount {
  positive: number;
  known: number;
  unknown: number;
}
export interface CohortStats {
  samples: number;
  returned: number;
  noAnswer: number;
  mention: SignalCount;
  citation: SignalCount;
  evidence: {
    runId: string;
    observedAt: string;
    dateSource: 'captured' | 'run';
    state: 'returned' | 'no-answer';
  }[];
}
export interface CohortGroup {
  series: string;
  prompt: string | null;
  providerId: string;
  engine: string | null;
  model: string | null;
  method: string | null;
  market: string | null;
  language: string | null;
  baseline: CohortStats;
  current: CohortStats;
  comparison: {
    status: 'comparable' | 'unknown-context' | 'baseline-only' | 'current-only';
    mentionDeltaPp: number | null;
    citationDeltaPp: number | null;
  };
}
export interface CohortReport {
  baseline: CohortStats & { from: string; to: string };
  current: CohortStats & { from: string; to: string };
  totalGroups: number;
  comparableGroups: number;
  limit: number;
  offset: number;
  groups: CohortGroup[];
}

const day = 86_400_000;
export function recentWindows(now = new Date()): Windows {
  const utcDate = (daysAgo: number) => new Date(now.getTime() - daysAgo * day).toISOString().slice(0, 10);
  return { baselineFrom: utcDate(14), baselineTo: utcDate(8), currentFrom: utcDate(7), currentTo: utcDate(1) };
}
export function validateWindows(windows: Windows): string | undefined {
  for (const key of windowKeys) {
    const date = windows[key];
    const time = Date.parse(date + 'T00:00:00Z');
    if (
      !/^\d{4}-\d{2}-\d{2}$/.test(date) ||
      date.startsWith('0000-') ||
      !Number.isFinite(time) ||
      new Date(time).toISOString().slice(0, 10) !== date
    )
      return 'Choose a valid UTC date for each boundary.';
  }
  for (const [label, start, end] of [
    ['Baseline', windows.baselineFrom, windows.baselineTo],
    ['Current', windows.currentFrom, windows.currentTo]
  ]) {
    if (end < start) return label + ' must end on or after its start date.';
    if (Date.parse(end) - Date.parse(start) >= 365 * day) return 'Each window can include up to 365 days.';
  }
  if (windows.baselineTo >= windows.currentFrom) return 'The baseline must end before the current window begins.';
}
