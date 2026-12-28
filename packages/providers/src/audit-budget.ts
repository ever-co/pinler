import type { Result } from './contracts.js';
import type { fetchPublic } from './crawler.js';

export const auditLimits = {
  durationMs: 90_000,
  requests: 125,
  transferBytes: 24_000_000,
  evidenceBytes: 2_000_000,
  observations: 5_000,
  recommendations: 2_000,
  pageFindings: 512,
};
export class AuditLimit extends Error {}

export function auditBudget(fetchResource: typeof fetchPublic, limits = auditLimits) {
  const started = performance.now();
  const end = started + limits.durationMs;
  const signal = AbortSignal.timeout(limits.durationMs);
  let requests = 0, transferBytes = 0, evidenceBytes = 0;
  let stop: string | undefined;
  function exhausted(message: string): never {
    stop ??= message;
    throw new AuditLimit(stop);
  }
  function checkTime() {
    if (stop) throw new AuditLimit(stop);
    if (signal.aborted || performance.now() >= end) exhausted('The crawl duration limit was reached.');
  }
  function charge(bytes: number) {
    transferBytes += bytes;
    if (transferBytes > limits.transferBytes) exhausted('The total transfer limit was reached.');
  }
  const fetch: typeof fetchPublic = async (url, domain, options = {}) => {
    checkTime();
    if (transferBytes >= limits.transferBytes) exhausted('The total transfer limit was reached.');
    if (requests >= limits.requests) exhausted('The HTTP request limit was reached.');
    requests++;
    let measured = false;
    const response = fetchResource(url, domain, {
      ...options, signal, onBytes: bytes => { measured = true; charge(bytes); }
    });
    // DNS resolution can outlive an HTTP timeout. Release the worker even if resolution is still pending.
    let rejectWait: () => void = () => {};
    const cutoff = new Promise<never>((_, reject) => {
      rejectWait = () => reject(new AuditLimit('The crawl duration limit was reached.'));
      signal.addEventListener('abort', rejectWait, { once: true });
    });
    const res = await Promise.race([response, cutoff]).finally(() => signal.removeEventListener('abort', rejectWait));
    if (!measured) charge(Buffer.byteLength(res.body));
    checkTime();
    return res;
  };
  function append(page: Result, all: Result) {
    if (all.observations.length + page.observations.length > limits.observations ||
        all.recommendations.length + page.recommendations.length > limits.recommendations) {
      exhausted('The stored page evidence limit was reached.');
    }
    const offset = all.observations.length;
    const actions = page.recommendations.map(action => ({ ...action, evidence: action.evidence.map(i => i + offset) }));
    const bytes = Buffer.byteLength(JSON.stringify({ observations: page.observations, recommendations: actions }));
    if (evidenceBytes + bytes > limits.evidenceBytes) exhausted('The stored page evidence limit was reached.');
    all.observations.push(...page.observations);
    all.recommendations.push(...actions);
    evidenceBytes += bytes;
  }
  return { fetch, signal, checkTime, append, usage: () => ({
    requests, transferBytes, evidenceBytes, elapsedMs: Math.round(performance.now() - started),
  }) };
}
