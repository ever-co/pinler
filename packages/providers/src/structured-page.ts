import { createHash } from 'node:crypto';
import { load } from 'cheerio';
import type { PageRule, RuleFinding } from '@ever-pinler/plugin-sdk';

const limits = { scripts: 16, nodes: 64, depth: 8, preview: 160 };
const schemaContext = /^https?:\/\/schema\.org\/?$/;
const schemaType = /^https?:\/\/schema\.org\//;
const articleTypes = ['Article', 'NewsArticle', 'BlogPosting'];
type JsonObject = Record<string, unknown>;
type Role = 'root' | 'question' | 'answer';
type Location = { block: number; pointer: string };

function object(value: unknown): value is JsonObject {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function usesSchema(context: unknown): boolean {
  if (typeof context === 'string') return schemaContext.test(context);
  return object(context) && Object.keys(context).length === 1 &&
    typeof context['@vocab'] === 'string' && /^https?:\/\/schema\.org\/$/.test(context['@vocab']);
}

export const structuredPageEvidence: PageRule = {
  version: 1,
  id: 'structured-page-evidence',
  optIn: true,
  inspect(sample) {
    const $ = load(sample.html);
    const scripts = $('script[type]').toArray().filter((el) =>
      $(el).attr('type')?.split(';')[0].trim().toLowerCase() === 'application/ld+json');
    const findings: RuleFinding[] = [];
    const issues = new Map<string, Location>();
    const entities = { articles: 0, faqPages: 0, questions: 0, answers: 0 };
    let visited = 0;
    let parsed = 0;
    function issue(reason: string, location: Location) {
      if (!issues.has(reason)) issues.set(reason, location);
    }

    // Only claim what this compact node says. JSON-LD can distribute an identified subject across nodes.
    function field(node: JsonObject, at: Location, type: string, property: string, text: boolean, parent?: string) {
      const exists = Object.hasOwn(node, property);
      const value = node[property];
      const pointer = exists ? at.pointer + '/' + property : at.pointer;
      const location = { block: at.block, pointer };
      const empty = value === null || (typeof value === 'string' && !value.trim()) ||
        (Array.isArray(value) && !value.length);
      let state: string;
      let preview: string | undefined;
      let truncated = false;
      if (!exists) state = 'absent on node';
      else if (empty) state = 'empty';
      else if (!text) state = 'declared';
      else if (typeof value === 'string') {
        state = 'text observed';
        const characters = [...value.trim().slice(0, 2 * (limits.preview + 1))];
        preview = characters.slice(0, limits.preview).join('').replace(/\0|[\uD800-\uDFFF]/gu, '\uFFFD');
        truncated = characters.length > limits.preview;
      } else {
        state = 'uninspected value';
        issue('Text in another representation was not interpreted.', location);
      }
      const missing = state === 'absent on node' || state === 'empty';
      const identified = Object.hasOwn(node, '@id');
      if (missing && identified) issue('An identified node may have fields in another description.', at);
      const subject = [node['@id'], property !== 'name' && node.name, property !== 'headline' && node.headline, parent]
        .find((candidate): candidate is string => typeof candidate === 'string' && !!candidate.trim());
      const subjectKey = subject ? createHash('sha256').update(subject).digest('base64url') : null;
      const finding: RuleFinding = {
        observation: {
          kind: 'structured-page-field', label: type + ' ' + property, value: preview ?? state,
          details: {
            ...location, nodePointer: at.pointer, entityType: type, property, state, truncated,
            comparisonScope: JSON.stringify([at.block, at.pointer, subjectKey]),
            comparable: state !== 'uninspected value' && !(missing && identified),
          },
        },
      };
      if (missing && !identified) {
        finding.action = {
          title: 'Review ' + type + ' ' + property,
          reason: 'JSON-LD block ' + at.block + ', node ' + (at.pointer || '(root)') +
            ', records ' + property + ' as ' + state + '. Check the source markup against the published page.',
          priority: 'low',
        };
      }
      findings.push(finding);
      return exists && !empty;
    }

    function visit(value: unknown, at: Location, inheritedSchema: boolean, role: Role, depth: number, parent?: string) {
      if (depth > limits.depth || visited >= limits.nodes) {
        issue('The node or depth limit left more markup uninspected.', at);
        return;
      }
      visited++;
      if (Array.isArray(value)) {
        for (const [index, entry] of value.entries()) {
          const child = { block: at.block, pointer: at.pointer + '/' + index };
          visit(entry, child, inheritedSchema, role, depth + 1, parent);
          if (visited >= limits.nodes || depth >= limits.depth) {
            if (index + 1 < value.length) issue('The node or depth limit left more markup uninspected.',
              { block: at.block, pointer: at.pointer + '/' + (index + 1) });
            break;
          }
        }
        return;
      }
      if (!object(value)) {
        issue('A node was not an inline JSON object.', at);
        return;
      }
      const schema = Object.hasOwn(value, '@context') ? usesSchema(value['@context']) : inheritedSchema;
      const child = (key: string, childRole: Role) => {
        const subject = [value['@id'], value.name, parent].find((item): item is string => typeof item === 'string');
        visit(value[key], { block: at.block, pointer: at.pointer + '/' + key }, schema, childRole, depth + 1, subject);
      };
      // Graph entries may supply their own context even if the container has none.
      if (Object.hasOwn(value, '@graph')) child('@graph', 'root');
      if (!schema) {
        if (Object.hasOwn(value, '@context') || Object.hasOwn(value, '@type') || !Object.hasOwn(value, '@graph'))
          issue('A missing or unsupported context left a node uninterpreted.', at);
        return;
      }
      if (Object.keys(value).some((key) => key.includes(':') ||
        (key.startsWith('@') && !['@context', '@type', '@graph', '@id'].includes(key)))) {
        issue('Expanded properties or additional JSON-LD keywords were not interpreted.', at);
        return;
      }
      const rawTypes = Array.isArray(value['@type']) ? value['@type'] : [value['@type']];
      const types = rawTypes.flatMap((item) => typeof item === 'string' ? [item.replace(schemaType, '')] : []);
      if (role === 'root') {
        if (!types.length && !Object.hasOwn(value, '@graph')) {
          issue('A graph entry without a declared type was not interpreted.', at);
          return;
        }
        const article = articleTypes.find((type) => types.includes(type));
        if (article) {
          entities.articles++;
          field(value, at, article, 'headline', true);
          field(value, at, article, 'datePublished', true);
        }
        if (types.includes('FAQPage')) {
          entities.faqPages++;
          if (field(value, at, 'FAQPage', 'mainEntity', false)) child('mainEntity', 'question');
        }
      } else if (role === 'question' && types.includes('Question')) {
        entities.questions++;
        field(value, at, 'Question', 'name', true);
        if (field(value, at, 'Question', 'acceptedAnswer', false)) child('acceptedAnswer', 'answer');
      } else if (role === 'answer' && types.includes('Answer')) {
        entities.answers++;
        field(value, at, 'Answer', 'text', true, parent);
      } else {
        issue('A related entity was a reference or lacked the supported inline type.', at);
      }
    }

    if (scripts.length > limits.scripts)
      issue('The script limit left additional JSON-LD blocks uninspected.', { block: limits.scripts + 1, pointer: '' });
    for (const [index, script] of scripts.slice(0, limits.scripts).entries()) {
      const at = { block: index + 1, pointer: '' };
      if ($(script).attr('src') !== undefined) {
        issue('An external script was not inspected.', at);
        continue;
      }
      let data: unknown;
      try { data = JSON.parse($(script).text()); } catch {
        issue('A block could not be parsed as JSON.', at);
        continue;
      }
      parsed++;
      visit(data, at, false, 'root', 0);
    }
    findings.unshift({ observation: {
      kind: 'structured-page-coverage', label: 'Embedded Article and FAQ inspection',
      value: !scripts.length ? 'no JSON-LD blocks' : issues.size ? 'partial' : 'inspected',
      details: {
        scripts: scripts.length, parsed, visited, entities, limits,
        limitations: Array.from(issues, ([reason, firstOccurrence]) => ({ reason, ...firstOccurrence })),
      },
    } });
    return findings;
  },
};
