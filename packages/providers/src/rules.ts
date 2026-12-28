import { AuditLimit, auditLimits } from './audit-budget.js';
import { createRequire } from 'node:module';
import { load } from 'cheerio';
import { structuredPageEvidence } from './structured-page.js';
import type {
  PageRule,
  RecommendationRule,
  PageSample,
  RuleFinding,
  Context,
  Result,
} from '@ever-pinler/plugin-sdk';

const structure: PageRule = {
  version: 1,
  id: 'answer-structure',
  inspect(sample) {
    const $ = load(sample.html);
    const main = $('main,article').first();
    const scope = main.length ? main : $('body');
    const examples: string[] = [];
    let questions = 0;
    const found: RuleFinding[] = [];
    for (const el of scope.find('h2,h3').toArray()) {
      const title = $(el).text().trim();
      if (!/[?？]\s*$/.test(title)) continue;
      questions++;
      if (examples.length < 8) examples.push(title);
      let next = $(el).next();
      while (next.length && !next.text().trim()) next = next.next();
      if (!next.length || next.is('h1,h2,h3,h4,h5,h6')) {
        if (sample.method === 'http' && found.length >= auditLimits.pageFindings)
          throw new AuditLimit('The individual page finding limit was reached.');
        found.push({
          observation: { kind: 'answer-structure', label: 'Question without an adjacent answer', value: title },
          action: {
            title: 'Review the answer to “' + title + '”',
            reason: 'The captured question heading has no intervening text before the next heading or the end of the section. Check the visible page.',
            priority: 'medium',
          },
        });
      }
    }
    found.unshift({ observation: { kind: 'answer-structure', label: 'Question headings', value: questions, details: { examples } } });
    return found;
  },
};
const linkGaps: RecommendationRule = {
  version: 1,
  id: 'broken-inbound-links',
  evaluate(result) {
    return result.observations.flatMap((o, i) =>
      o.kind === 'link-metric' && o.label === 'broken backlinks' && typeof o.value === 'number' && o.value > 0
        ? [
            {
              title: 'Investigate broken inbound links',
              reason:
                'The supplier reported ' +
                o.value +
                ' broken backlinks. Inspect the individual referring and destination URLs before changing redirects.',
              priority: 'medium' as const,
              evidence: [i],
            },
          ]
        : [],
    );
  },
};
const pageRules = new Map<string, PageRule>(),
  recommendationRules = new Map<string, RecommendationRule>();
function add<T extends { version: 1; id: string }>(map: Map<string, T>, rule: T) {
  if (!rule || rule.version !== 1 || !/^[a-z][a-z0-9-]+$/.test(rule.id) || map.has(rule.id))
    throw new Error('Incompatible or duplicate rule.');
  map.set(rule.id, rule);
}
export function registerPageRule(rule: PageRule) {
  if (typeof rule?.inspect !== 'function') throw new Error('Page rule must define inspect.');
  if (rule.optIn !== undefined && typeof rule.optIn !== 'boolean')
    throw new Error('Page rule optIn must be a boolean.');
  add(pageRules, rule);
}
export function registerRecommendationRule(rule: RecommendationRule) {
  if (typeof rule?.evaluate !== 'function') throw new Error('Recommendation rule must define evaluate.');
  add(recommendationRules, rule);
}
registerPageRule(structure);
registerPageRule(structuredPageEvidence);
registerRecommendationRule(linkGaps);
const require = createRequire(import.meta.url);
for (const spec of (process.env.PINLER_RULE_MODULES ?? '')
  .split(',')
  .map((s) => s.trim())
  .filter(Boolean)) {
  const pack = require(spec);
  for (const rule of pack.pageRules ?? []) registerPageRule(rule);
  for (const rule of pack.recommendationRules ?? []) registerRecommendationRule(rule);
}
export function optionalPageRuleIds() {
  return [...pageRules.values()].filter((rule) => rule.optIn).map((rule) => rule.id);
}

export async function inspectPage(sample: PageSample, result: Result, selectedRule?: string) {
  let count = 0;
  for (const rule of pageRules.values()) {
    if (rule.optIn && rule.id !== selectedRule) continue;
    const findings = await rule.inspect(sample);
    count += findings.length;
    if (sample.method === 'http' && count > auditLimits.pageFindings) throw new AuditLimit('The individual page finding limit was reached.');
    for (const f of findings) {
      const evidence =
        result.observations.push({
          ...f.observation,
          url: sample.url,
          details: { ...f.observation.details, rule: rule.id, method: sample.method },
        }) - 1;
      if (f.action) result.recommendations.push({ ...f.action, evidence: [evidence] });
    }
  }
}
export async function applyRecommendations(result: Result, ctx: Context) {
  for (const rule of recommendationRules.values()) {
    for (const action of await rule.evaluate(result, ctx)) {
      if (
        !action.evidence.length ||
        action.evidence.some((i) => !Number.isInteger(i) || i < 0 || i >= result.observations.length)
      )
        throw new Error('Rule returned an invalid evidence reference.');
      result.recommendations.push(action);
    }
  }
  return result;
}
