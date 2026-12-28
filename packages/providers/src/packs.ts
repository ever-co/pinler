import { readFileSync } from 'node:fs';
import { isAbsolute } from 'node:path';
import { z } from 'zod';
import type { Operation, ResearchPack } from '@ever-pinler/plugin-sdk';

const id = z.string().regex(/^[a-z][a-z0-9-]{0,63}$/);
const text = z.string().trim().min(1).max(160);
const fieldValue = z.union([z.string().min(1).max(2000), z.number().finite()]);
const definition = z.strictObject({
  schemaVersion: z.literal(1), id, revision: z.int().positive(), name: text,
  description: z.string().trim().min(1).max(480), category: z.enum(['industry', 'locale']),
  market: z.string().regex(/^[A-Z]{2}$/).optional(),
  language: z.string().regex(/^[a-z]{2,3}(?:-[A-Z]{2})?$/).optional(),
  checks: z.array(z.strictObject({
    id, name: text, kind: z.enum(['keyword','prompt','page','domain','custom']),
    providerId: id, capability: id, input: z.record(z.string().regex(/^[a-z][A-Za-z0-9_-]{0,63}$/), fieldValue),
  })).min(1).max(40),
});
type Manifest = { id: string; operations: Record<string, Operation> };
type Project = { name: string; domain: string; market: string; language: string };
const fieldNames = ['name', 'domain', 'market', 'language'] as const;

function render(value: string, project: Project) {
  return value.replace(/\{\{([^{}]+)\}\}/g, (_token, key: string) => {
    const field = fieldNames.find(name => name === key);
    if (!field) throw new Error('Unknown project field in a research pack.');
    return project[field];
  });
}

export function resolvePackCheck(check: ResearchPack['checks'][number], project: Project) {
  return {
    name: render(check.name, project), providerId: check.providerId, capability: check.capability, kind: check.kind,
    input: Object.fromEntries(Object.entries(check.input).map(([key, value]) =>
      [key, typeof value === 'string' ? render(value, project) : value])),
  };
}

export function packMatchesProject(pack: ResearchPack, project: Project) {
  return (!pack.market || pack.market === project.market) &&
    (!pack.language || pack.language === project.language || pack.language === project.language.split('-')[0]);
}

const builtins: ResearchPack[] = [
  {
    schemaVersion: 1, id: 'retail-discovery', revision: 1, category: 'industry', language: 'en',
    name: 'Retail discovery', description: 'Track return-policy search results, buyer questions and the storefront’s technical health.',
    checks: [
      { id: 'return-policy', name: 'Return policy search', kind: 'keyword', providerId: 'serpapi', capability: 'rank',
        input: { keyword: '{{domain}} return policy', device: 'desktop' } },
      { id: 'buyer-question', name: 'Returns in AI answers', kind: 'prompt', providerId: 'searchapi', capability: 'answers',
        input: { prompt: 'How do I return an order from {{domain}}?', brand: '{{domain}}' } },
      { id: 'storefront', name: 'Storefront site audit', kind: 'page', providerId: 'page-audit', capability: 'audit',
        input: { url: 'https://{{domain}}/', maxPages: 3 } },
    ],
  },
  {
    schemaVersion: 1, id: 'search-es', revision: 1, category: 'locale', market: 'ES', language: 'es',
    name: 'Búsqueda en España', description: 'Comprueba búsquedas de marca en móvil y las preguntas sobre opiniones en España.',
    checks: [
      { id: 'opiniones', name: 'Opiniones en búsquedas móviles', kind: 'keyword', providerId: 'serpapi', capability: 'rank',
        input: { keyword: '{{domain}} opiniones', device: 'mobile', country: 'ES' } },
      { id: 'pregunta', name: 'Opiniones en respuestas', kind: 'prompt', providerId: 'searchapi', capability: 'answers',
        input: { prompt: '¿Qué opiniones hay sobre {{domain}} en España?', brand: '{{domain}}' } },
    ],
  },
];

export function loadResearchPacks(providers: Manifest[], sources = process.env.PINLER_RESEARCH_PACK_FILES): ResearchPack[] {
  const packs: ResearchPack[] = [];
  const values: unknown[] = [...builtins];
  for (const file of sources?.split(',').map(file => file.trim()).filter(Boolean) ?? []) {
    if (!isAbsolute(file)) throw new Error('Research pack files require absolute paths.');
    values.push(JSON.parse(readFileSync(file, 'utf8')));
  }
  for (const raw of values) {
    const pack = definition.parse(raw);
    if (packs.some(existing => existing.id === pack.id)) throw new Error('Duplicate research pack ID: ' + pack.id);
    if (pack.category === 'locale' && !pack.language && !pack.market) throw new Error('A locale pack requires a language or market.');
    const used = new Set<string>();
    for (const check of pack.checks) {
      if (used.has(check.id)) throw new Error('Duplicate research pack check: ' + check.id);
      used.add(check.id);
      const op = providers.find(p => p.id === check.providerId)?.operations[check.capability];
      if (!op) throw new Error('Unknown provider operation in pack ' + pack.id + ': ' + check.id);
      const bindable = [check.name, ...Object.values(check.input).filter((value): value is string => typeof value === 'string')];
      for (const value of bindable) {
        const expanded = render(value, {name:'Project',domain:'example.org',market:'US',language:'en'});
        if (expanded.includes('{{') || expanded.includes('}}')) throw new Error('Malformed project field in pack ' + pack.id);
      }
      for (const [key, value] of Object.entries(check.input)) {
        const field = op.fields.find(field => field.name === key);
        if (!field || (field.type === 'number' ? typeof value !== 'number' : typeof value !== 'string') ||
            (field.type === 'select' && !field.options?.includes(String(value)))) {
          throw new Error('Invalid operation field in pack ' + pack.id + ': ' + key);
        }
      }
      for (const field of op.fields) {
        if (field.required && !Object.hasOwn(check.input, field.name)) throw new Error('Missing pack input: ' + field.name);
      }
    }
    packs.push(pack);
  }
  return packs;
}
