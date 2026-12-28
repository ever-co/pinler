import { templateFields, type TemplateField } from './schema.js';

export interface EntryProfile {
  name: string;
  summary: string;
  description: string;
  websiteUrl: string | null;
  repositoryUrl: string | null;
  license: string | null;
}
export type EntryValues = Record<TemplateField, string>;

export function slugify(value: string) {
  return value.toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 80);
}

export function githubRepository(url: string | null) {
  if (!url) return null;
  const match = /^https:\/\/(?:www\.)?github\.com\/([A-Za-z0-9][A-Za-z0-9-]{0,38})\/([A-Za-z0-9._-]{1,100}?)(?:\.git)?\/?$/i.exec(url);
  if (!match) return null;
  const repo = match[2]!;
  if (repo === '.' || repo === '..') return null;
  return { owner: match[1]!, repo };
}

// A path inside the destination's repository. Null when a value adds a folder, or a segment is empty or climbs out.
export function entryPath(template: string, values: EntryValues) {
  const nested = usedFields(template).some(field => /[/\\]/.test(values[field]));
  if (nested) return null;
  const path = render(template, values);
  const unsafe = path.split('/').some(segment => segment === '' || segment === '.' || segment === '..');
  if (unsafe) return null;
  return path;
}

export function entryValues(profile: EntryProfile, category = ''): EntryValues {
  const repository = githubRepository(profile.repositoryUrl);
  const url = profile.websiteUrl ?? profile.repositoryUrl ?? '';
  const repo = repository?.repo ?? '';
  const slugSource = repo || profile.name;
  return {
    name: profile.name, summary: profile.summary, description: profile.description, url,
    websiteUrl: profile.websiteUrl ?? '', repositoryUrl: profile.repositoryUrl ?? '',
    fullName: repository ? repository.owner + '/' + repository.repo : '', owner: repository?.owner ?? '', repo,
    license: profile.license ?? '', slug: slugify(slugSource), category,
  };
}

export function render(template: string, values: EntryValues) {
  return template.replace(/\{\{\s*([A-Za-z]+)(\|json|\|url)?\s*\}\}/g, (_match, field: string, filter?: string) => {
    if (!(templateFields as readonly string[]).includes(field)) throw new Error('Unknown template field: ' + field);
    const value = values[field as TemplateField];
    if (filter === '|json') return JSON.stringify(value);
    if (filter === '|url') return encodeURIComponent(value);
    return value;
  });
}

export function usedFields(template: string) {
  return [...template.matchAll(/\{\{\s*([A-Za-z]+)(?:\|json|\|url)?\s*\}\}/g)].map(match => match[1] as TemplateField);
}

// The destination's own search for this product, when its playbook names one.
export function searchAddress(searchTemplate: string, profile: EntryProfile) {
  return render(searchTemplate, entryValues(profile));
}

// The text a results page shows for this product, or null when the profile lacks a field it needs.
export function searchMatch(matchTemplate: string, profile: EntryProfile) {
  const values = entryValues(profile);
  const missing = usedFields(matchTemplate).some(field => values[field] === '');
  if (missing) return null;
  return render(matchTemplate, values);
}
