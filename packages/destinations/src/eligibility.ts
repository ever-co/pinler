import type { FactName, Playbook } from './schema.js';

export interface RepositoryFacts {
  createdAt: string | null;
  stars: number | null;
  forks: number | null;
  license: string | null;
  archived: boolean | null;
  releaseCount: number | null;
  firstReleaseAt: string | null;
  pushedAt: string | null;
}
export interface FactSource {
  repository: RepositoryFacts | null;
  openSource: boolean | null;
}
export interface UnmetRule {
  fact: FactName;
  reason: string;
  actual: number | string | boolean | null;
  qualifiesOn: string | null;
}
export interface Eligibility {
  eligible: boolean;
  unmet: UnmetRule[];
  unknown: { fact: FactName; reason: string }[];
}

const day = 86_400_000;
const daysSince = (value: string | null, now: Date) => value === null ? null : Math.floor((now.getTime() - Date.parse(value)) / day);
const dateAfter = (value: string | null, days: number) => {
  if (value === null) return null;
  return new Date(Date.parse(value) + days * day).toISOString().slice(0, 10);
};

function value(fact: FactName, source: FactSource, now: Date) {
  const repository = source.repository;
  if (fact === 'profile.openSource') return source.openSource;
  if (!repository) return null;
  if (fact === 'repository.ageDays') return daysSince(repository.createdAt, now);
  if (fact === 'repository.firstReleaseAgeDays') return daysSince(repository.firstReleaseAt, now);
  if (fact === 'repository.lastPushDays') return daysSince(repository.pushedAt, now);
  if (fact === 'repository.stars') return repository.stars;
  if (fact === 'repository.forks') return repository.forks;
  if (fact === 'repository.license') return repository.license;
  if (fact === 'repository.archived') return repository.archived;
  return repository.releaseCount;
}

// Age rules can be met later by waiting, so the person learns the date instead of a bare refusal.
function qualifiesOn(fact: FactName, min: number, source: FactSource) {
  if (fact === 'repository.ageDays') return dateAfter(source.repository?.createdAt ?? null, min);
  if (fact === 'repository.firstReleaseAgeDays') return dateAfter(source.repository?.firstReleaseAt ?? null, min);
  return null;
}

export function checkEligibility(playbook: Playbook, source: FactSource, now = new Date()): Eligibility {
  const unmet: UnmetRule[] = [];
  const unknown: Eligibility['unknown'] = [];
  for (const rule of playbook.eligibility) {
    const actual = value(rule.fact, source, now);
    const present = actual !== null && actual !== '';
    if (rule.present !== undefined && present !== rule.present) {
      unmet.push({ fact: rule.fact, reason: rule.reason, actual, qualifiesOn: null });
      continue;
    }
    const comparesValue = rule.min !== undefined || rule.max !== undefined || rule.equals !== undefined;
    if (!comparesValue) continue;
    if (actual === null) {
      unknown.push({ fact: rule.fact, reason: rule.reason });
      continue;
    }
    const belowMin = rule.min !== undefined && typeof actual === 'number' && actual < rule.min;
    const aboveMax = rule.max !== undefined && typeof actual === 'number' && actual > rule.max;
    const differs = rule.equals !== undefined && actual !== rule.equals;
    if (belowMin) unmet.push({ fact: rule.fact, reason: rule.reason, actual, qualifiesOn: qualifiesOn(rule.fact, rule.min!, source) });
    else if (aboveMax || differs) unmet.push({ fact: rule.fact, reason: rule.reason, actual, qualifiesOn: null });
  }
  return { eligible: unmet.length === 0, unmet, unknown };
}
