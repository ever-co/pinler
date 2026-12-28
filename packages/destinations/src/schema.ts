import { z } from 'zod';

export const productKinds = [
  'mcp-server', 'ai-agent', 'library', 'cli', 'developer-tool', 'web-app', 'saas', 'api', 'dataset', 'plugin',
  'mobile-app', 'desktop-app', 'template', 'other',
] as const;
export const destinationKinds = ['curated-list', 'registry', 'directory', 'launch-platform'] as const;
export const methods = ['github-pull-request', 'github-issue', 'registry-api', 'web-form', 'none'] as const;
export const automationModes = ['automatic', 'prepared', 'closed'] as const;
export const factNames = [
  'repository.ageDays', 'repository.stars', 'repository.forks', 'repository.license', 'repository.archived',
  'repository.releaseCount', 'repository.firstReleaseAgeDays', 'repository.lastPushDays', 'profile.openSource',
] as const;
export const templateFields = [
  'name', 'summary', 'description', 'url', 'websiteUrl', 'repositoryUrl', 'fullName', 'owner', 'repo', 'license',
  'slug', 'category',
] as const;

const date = z.string().regex(/^\d{4}-\d{2}-\d{2}$/);
const https = z.url({ protocol: /^https$/ }).max(2048);
const text = (max: number) => z.string().trim().min(1).max(max);
const repository = z.string().regex(/^[A-Za-z0-9][A-Za-z0-9-]{0,38}\/[A-Za-z0-9._-]{1,100}$/);
const filePath = z.string().regex(/^(?!\/)(?!.*\.\.)[A-Za-z0-9._\/{}-]{1,200}$/);
const placeholder = /\{\{\s*([A-Za-z]+)(\|json|\|url)?\s*\}\}/g;
const template = (max: number) => text(max).refine(value => {
  const stripped = value.replace(placeholder, (_match, field: string) =>
    (templateFields as readonly string[]).includes(field) ? '' : '{{');
  return !stripped.includes('{{') && !stripped.includes('}}');
}, 'Templates may only use the documented profile fields.');
const urlPlaceholder = /\{\{\s*([A-Za-z]+)\|url\s*\}\}/g;
function filledWith(value: string, stand: string) {
  return value.replace(urlPlaceholder, (_match, field: string) =>
    (templateFields as readonly string[]).includes(field) ? stand : '{{');
}
// Profile values enter a search address only URL-encoded and after its host, so a product name cannot change where it points.
function fillsSearch(value: string) {
  const first = filledWith(value, 'x');
  const placesAField = first !== value;
  const leftovers = first.includes('{{') || first.includes('}}');
  if (!placesAField || leftovers) return false;
  if (!https.safeParse(first).success) return false;
  return new URL(first).origin === new URL(filledWith(value, 'y')).origin;
}
const searchTemplate = z.string().max(2048)
  .refine(fillsSearch, 'A search address is an https address that places profile fields as {{field|url}}.');
const identityFields = ['fullName', 'owner', 'repo', 'websiteUrl', 'repositoryUrl'];
// A result names the product by its repository or website, never by its name, which a results page repeats anyway.
function namesIdentity(value: string) {
  const used = [...value.matchAll(placeholder)];
  const plain = used.every(match => match[2] === undefined);
  const identity = used.every(match => identityFields.includes(match[1]!));
  return used.length > 0 && plain && identity;
}
const matchTemplate = template(300)
  .refine(namesIdentity, 'A search match places only repository or website fields, such as {{fullName}}.');
function siteOf(url: string) {
  try {
    return new URL(url).hostname.toLowerCase().replace(/^www\./, '');
  } catch {
    return null;
  }
}
// Pinler reads listing pages only on the destination's site or one of its subdomains.
function onOwnSite(searchUrl: string, site: string) {
  const host = siteOf(filledWith(searchUrl, 'x'));
  const own = siteOf(site);
  if (!host || !own) return false;
  return host === own || host.endsWith('.' + own);
}

const markdownList = z.strictObject({
  layout: z.literal('markdown-list'),
  repository,
  file: filePath,
  sections: z.enum(['by-heading', 'single']),
  section: text(160).optional(),
  ordering: z.enum(['alphabetical', 'append']),
});
const filePerEntry = z.strictObject({
  layout: z.literal('file-per-entry'),
  repository,
  path: template(200),
  content: template(8000),
});
const rule = z.strictObject({
  fact: z.enum(factNames),
  min: z.number().finite().optional(),
  max: z.number().finite().optional(),
  present: z.boolean().optional(),
  equals: z.union([z.boolean(), text(80)]).optional(),
  reason: text(240),
}).refine(item => [item.min, item.max, item.present, item.equals].some(value => value !== undefined),
  'An eligibility rule needs min, max, present or equals.');

export const playbookSchema = z.strictObject({
  schemaVersion: z.literal(1),
  id: z.string().regex(/^(github|registry|directory|platform):[a-z0-9][a-z0-9._\/-]{0,158}$/),
  revision: z.int().positive(),
  kind: z.enum(destinationKinds),
  name: text(160),
  url: https,
  description: text(480).optional(),
  topics: z.array(text(60)).min(1).max(12),
  accepts: z.array(z.enum(productKinds)).min(1),
  method: z.enum(methods),
  automation: z.enum(automationModes),
  target: z.discriminatedUnion('layout', [markdownList, filePerEntry]).optional(),
  // The item text only: the bullet and indentation come from the list it joins.
  entry: z.strictObject({
    template: template(600).refine(value => !/^[-*+]\s/.test(value), 'Leave the list bullet out of the entry template.'),
    summaryMaxLength: z.int().min(20).max(500),
  }).optional(),
  pullRequest: z.strictObject({
    title: template(160),
    body: template(4000).optional(),
    openLimitPerAuthor: z.int().min(1).max(20).optional(),
  }).optional(),
  issue: z.strictObject({ repository, title: template(160), body: template(4000), form: filePath.optional() }).optional(),
  form: z.strictObject({ url: https }).optional(),
  // The destination's public search, read to tell whether the product is listed already. `match` is the text a result
  // shows for the product when its links lead to the destination's own pages.
  search: z.strictObject({ url: searchTemplate, match: matchTemplate.optional() }).optional(),
  registry: z.strictObject({ api: z.literal('mcp-registry') }).optional(),
  eligibility: z.array(rule).max(12).default([]),
  requires: z.array(z.strictObject({
    destination: z.string().min(3).max(170),
    state: z.enum(['sent', 'accepted', 'listed']),
  })).max(6).default([]),
  policy: z.strictObject({
    generatedText: z.enum(['allowed', 'disclose', 'forbidden']),
    rulesUrl: https.optional(),
    checklist: z.array(text(240)).max(12).default([]),
  }),
  throughput: z.strictObject({
    mergedPullRequests90d: z.int().min(0),
    openPullRequests: z.int().min(0).optional(),
    measuredAt: date,
  }).optional(),
  cost: z.enum(['free', 'freemium', 'paid', 'unknown']).default('free'),
  // Only a review time the destination publishes, with the page that says it. Left out when unknown, never estimated.
  review: z.strictObject({ days: z.int().min(0).max(365), source: https, readAt: date }).optional(),
  verifiedAt: date.nullable(),
  staleAfterDays: z.int().min(7).max(365).default(60),
}).superRefine((playbook, context) => {
  const problem = (message: string) => context.addIssue({ code: 'custom', message });
  if (playbook.method === 'github-pull-request') {
    if (!playbook.target || !playbook.pullRequest) problem('A pull request destination needs a target and pull request text.');
    const target = playbook.target;
    if (target?.layout === 'markdown-list') {
      if (!playbook.entry) problem('A Markdown list needs an entry template.');
      if (target.sections === 'single' && !target.section) problem('A single-section list names its section.');
    }
  }
  if (playbook.method === 'github-issue' && !playbook.issue) problem('An issue destination needs issue text.');
  if (playbook.method === 'web-form' && !playbook.form) problem('A form destination needs the form address.');
  if (playbook.method === 'registry-api' && !playbook.registry) problem('A registry destination names its API.');
  if (playbook.search && !onOwnSite(playbook.search.url, playbook.url)) problem('A search address is on the destination\'s own site.');
  const machineRoute = playbook.method === 'github-pull-request' || playbook.method === 'registry-api';
  if (playbook.automation === 'automatic' && !machineRoute) problem('Only pull request and registry routes can be automatic.');
  if (playbook.automation === 'automatic' && !playbook.verifiedAt) problem('An unverified playbook cannot be automatic.');
  if (playbook.automation === 'automatic' && playbook.policy.generatedText === 'forbidden') {
    problem('A destination that forbids generated text is prepared for the person, never automatic.');
  }
  const githubId = /^github:([^/]+\/[^/]+)$/.exec(playbook.id)?.[1];
  const targetRepository = playbook.target?.repository ?? playbook.issue?.repository;
  if (githubId && targetRepository && githubId !== targetRepository.toLowerCase()) {
    problem('A GitHub destination ID matches its repository.');
  }
});

export type Playbook = z.infer<typeof playbookSchema>;
export type ProductKind = typeof productKinds[number];
export type FactName = typeof factNames[number];
export type TemplateField = typeof templateFields[number];
