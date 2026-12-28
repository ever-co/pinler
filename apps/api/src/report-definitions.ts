import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { citationBuckets, type ReportDefinition } from '@ever-pinler/plugin-sdk';

const topicGaps: ReportDefinition = {
  version: 1, id: 'answer-topic-gaps', title: 'Answer topic gaps',
  description: 'Observed buyer questions where a complete answer source list cited a competing site and contained no project citation.',
  capability: 'answer-citation-evidence', groupBy: 'question', include: ['competing-no-owned'],
};
const idPattern = /^[a-z][a-z0-9-]{1,63}$/;
const text = (value: unknown, limit: number) => typeof value === 'string' && Boolean(value.trim()) && value.length <= limit;
function definition(value: unknown): ReportDefinition {
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error('Invalid reporting extension.');
  const d = value as Record<string, unknown>;
  if (Object.keys(d).some(key => !Object.hasOwn(topicGaps, key)) || d.version !== 1 ||
    typeof d.id !== 'string' || !idPattern.test(d.id) || !text(d.title, 100) || !text(d.description, 500) ||
    d.capability !== 'answer-citation-evidence' || (d.groupBy !== 'question' && d.groupBy !== 'question-engine') ||
    !Array.isArray(d.include) || !d.include.length || d.include.length !== new Set(d.include).size ||
    d.include.some(bucket => !citationBuckets.includes(bucket))) throw new Error('Unsupported reporting extension definition.');
  return value as ReportDefinition;
}
export function loadReports(paths = process.env.PINLER_REPORT_DEFINITIONS) {
  const result = new Map([[topicGaps.id, topicGaps]]);
  for (const entry of (paths ?? '').split(',').map(s => s.trim()).filter(Boolean)) {
    const d = definition(JSON.parse(readFileSync(resolve(entry), 'utf8')));
    if (result.has(d.id)) throw new Error('Duplicate reporting extension ID.');
    result.set(d.id, d);
  }
  return result;
}
