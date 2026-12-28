import { createHash } from 'node:crypto';
import { effectiveAutomation, isStale } from './catalog.js';
import { checkEligibility, type FactSource } from './eligibility.js';
import { findExisting, insertEntry, listSections, type Section } from './markdown.js';
import { mcpRegistryChange } from './mcp-registry.js';
import { entryPath, entryValues, render, usedFields, type EntryProfile } from './render.js';
import { takesListLine, takesRegistryDescription } from './summary.js';
import type { Playbook, ProductKind } from './schema.js';

export type ProblemCode = 'closed' | 'not-accepted' | 'ineligible' | 'duplicate' | 'section-required' | 'entry-too-long'
  | 'missing-field' | 'file-unavailable' | 'invalid-path' | 'invalid-entry';
export interface Problem {
  code: ProblemCode;
  message: string;
}
export interface TargetFile {
  branch: string;
  sha: string;
  content: string;
}
export interface PrepareInput {
  playbook: Playbook;
  profile: EntryProfile & { kind: ProductKind };
  facts: FactSource;
  section: string | null;
  // The current list file for a Markdown list, or whether the entry's own file already exists.
  file: TargetFile | null;
  pathExists?: boolean;
  // Whether the destination's own search already shows the product's website, repository or result link.
  listedInSearch?: boolean;
  entry?: string | null;
  now?: Date;
}
export interface PreparedChange {
  destinationId: string;
  destinationRevision: number;
  method: Playbook['method'];
  automation: Playbook['automation'];
  repository: string | null;
  base: { branch: string; sha: string } | null;
  branch: string | null;
  file: string | null;
  entry: string | null;
  line: number | null;
  before: string | null;
  after: string | null;
  section: string | null;
  content: string | null;
  pullRequest: { title: string; body: string } | null;
  issue: { repository: string; title: string; body: string; form: string | null } | null;
  form: { url: string } | null;
  checklist: string[];
  // The summary written for this destination alone. Absent when the profile's is used, so earlier drafts keep their hash.
  summary?: string;
  // Only on an entry for a registry with its own publishing route, so the hash of every other change stays as it was.
  registry?: { api: 'mcp-registry'; name: string };
}
export interface Prepared {
  change: PreparedChange;
  problems: Problem[];
  duplicates: { line: number; text: string }[];
  sections: Section[];
  hash: string;
  // The file as the pull request writes it. It follows from the change, so the hash leaves it out.
  write: { path: string; content: string } | null;
}

export function stableJson(value: unknown) {
  return JSON.stringify(value, (_key, item: unknown) => {
    if (item && typeof item === 'object' && !Array.isArray(item)) {
      const object = item as Record<string, unknown>;
      return Object.fromEntries(Object.keys(object).sort().map(key => [key, object[key]]));
    }
    return item;
  });
}

// The approval names this hash, so what is sent is exactly what the person saw.
export function changeHash(change: PreparedChange) {
  return createHash('sha256').update(stableJson(change)).digest('hex');
}

function refusedTextRule(ownSummary: boolean) {
  if (ownSummary) return 'This destination refuses generated text. Write its summary in your own words.';
  return 'This destination refuses generated text. The entry uses only the words in your product profile.';
}

function checklist(playbook: Playbook, now: Date, unknown: { reason: string }[], ownSummary: boolean) {
  const items = [...playbook.policy.checklist];
  if (!playbook.verifiedAt) items.push('Nobody has checked these rules yet. Read the destination\'s contribution guide before sending.');
  else if (isStale(playbook, now)) items.push('These rules were last checked on ' + playbook.verifiedAt + '. Read the contribution guide again before sending.');
  for (const item of unknown) items.push('Could not confirm: ' + item.reason);
  if (playbook.policy.generatedText === 'forbidden') items.push(refusedTextRule(ownSummary));
  if (playbook.policy.rulesUrl) items.push('Rules: ' + playbook.policy.rulesUrl);
  return items;
}

function disclosed(playbook: Playbook, body: string) {
  if (playbook.policy.generatedText !== 'disclose') return body;
  return body + '\n\nPrepared with Ever Pinler from the author\'s product profile and reviewed by the author before sending.';
}

export function prepareSubmission(input: PrepareInput): Prepared {
  const { playbook, profile } = input;
  const now = input.now ?? new Date();
  const problems: Problem[] = [];
  const automation = effectiveAutomation(playbook, now);
  if (automation === 'closed') problems.push({ code: 'closed', message: playbook.name + ' does not take submissions now.' });
  if (!playbook.accepts.includes(profile.kind)) {
    problems.push({ code: 'not-accepted', message: playbook.name + ' does not list this kind of product.' });
  }
  const eligibility = checkEligibility(playbook, input.facts, now);
  for (const rule of eligibility.unmet) {
    const later = rule.qualifiesOn ? ' The product qualifies from ' + rule.qualifiesOn + '.' : '';
    problems.push({ code: 'ineligible', message: rule.reason + later });
  }
  // A Markdown list takes the rewritten entry as its line and a registry as its description. Any other destination
  // takes it as its own summary.
  const takesLine = takesListLine(playbook);
  const takesDescription = takesRegistryDescription(playbook);
  let ownSummary: string | null = input.entry ?? null;
  if (takesLine || takesDescription) ownSummary = null;
  const written = ownSummary === null ? profile : { ...profile, summary: ownSummary };
  const values = entryValues(written, input.section ?? '');
  const templates = [playbook.entry?.template, playbook.pullRequest?.title, playbook.issue?.title,
    playbook.target?.layout === 'file-per-entry' ? playbook.target.path : undefined,
    playbook.target?.layout === 'file-per-entry' ? playbook.target.content : undefined];
  const fields = new Set(templates.filter((value): value is string => Boolean(value)).flatMap(usedFields));
  const empty = [...fields].filter(field => field !== 'category' && values[field] === '');
  for (const field of empty) problems.push({ code: 'missing-field', message: 'Add the product ' + field + ' to the profile.' });

  const change: PreparedChange = {
    destinationId: playbook.id, destinationRevision: playbook.revision, method: playbook.method, automation,
    repository: playbook.target?.repository ?? null, base: null, branch: null, file: null, entry: null, line: null,
    before: null, after: null, section: null, content: null, pullRequest: null, issue: null, form: null,
    checklist: checklist(playbook, now, eligibility.unknown, ownSummary !== null),
  };
  if (ownSummary !== null) change.summary = ownSummary;
  let duplicates: Prepared['duplicates'] = [];
  let write: Prepared['write'] = null;
  let sections: Section[] = [];
  const target = playbook.target;
  if (target?.layout === 'markdown-list' && playbook.entry) {
    const entry = input.entry ?? render(playbook.entry.template, values);
    const multiline = /[\r\n]/.test(entry);
    if (multiline) problems.push({ code: 'invalid-entry', message: 'Keep the entry on one line. The list takes one line per product.' });
    const maximum = playbook.entry.summaryMaxLength;
    // A rewritten entry gets the room of the generated one with a summary at the list's limit.
    const longest = render(playbook.entry.template, { ...values, summary: '' }).length + maximum;
    if (!input.entry && profile.summary.length > maximum) {
      problems.push({ code: 'entry-too-long', message: 'This list takes summaries up to ' + maximum
        + ' characters. Shorten the entry before approving it.' });
    }
    if (input.entry && entry.length > longest) {
      problems.push({ code: 'entry-too-long', message: 'This list takes entries up to ' + longest
        + ' characters. Shorten the entry before approving it.' });
    }
    change.entry = entry;
    change.file = target.file;
    if (!input.file) {
      problems.push({ code: 'file-unavailable', message: 'The list file ' + target.file + ' could not be read.' });
    } else {
      sections = listSections(input.file.content);
      duplicates = findExisting(input.file.content, profile);
      if (duplicates.length) {
        problems.push({ code: 'duplicate', message: 'The list already mentions this product on line ' + duplicates[0]!.line + '.' });
      }
      const section = target.sections === 'single' ? target.section! : input.section;
      if (section === null) {
        problems.push({ code: 'section-required', message: 'Choose the section of the list this product belongs in.' });
      } else if (!multiline) {
        try {
          const inserted = insertEntry(input.file.content, entry, { section, ordering: target.ordering, sortKey: profile.name });
          Object.assign(change, { line: inserted.line, before: inserted.before, after: inserted.after,
            section: inserted.section, entry: inserted.text });
          write = { path: target.file, content: inserted.content };
        } catch (error) {
          problems.push({ code: 'section-required', message: (error as Error).message });
        }
      }
      change.base = { branch: input.file.branch, sha: input.file.sha };
    }
  }
  if (target?.layout === 'file-per-entry') {
    const needsSection = usedFields(target.path).includes('category') && !input.section;
    const path = entryPath(target.path, values);
    if (needsSection) {
      problems.push({ code: 'section-required', message: 'Choose the section of the list this product belongs in.' });
    } else if (path === null) {
      problems.push({ code: 'invalid-path',
        message: 'This section or product name makes a file path the list cannot take. Choose another section.' });
    }
    change.file = path;
    change.content = render(target.content, values);
    if (path !== null) write = { path, content: change.content };
    if (input.pathExists) problems.push({ code: 'duplicate', message: 'The list already has a file at ' + change.file + '.' });
    if (input.file) change.base = { branch: input.file.branch, sha: input.file.sha };
  }
  if (playbook.pullRequest) {
    change.branch = 'pinler/add-' + values.slug;
    const defaultBody = 'Adds ' + profile.name + ': ' + written.summary;
    const body = playbook.pullRequest.body ? render(playbook.pullRequest.body, values) : defaultBody;
    change.pullRequest = { title: render(playbook.pullRequest.title, values), body: disclosed(playbook, body) };
  }
  if (playbook.issue) {
    change.issue = { repository: playbook.issue.repository, title: render(playbook.issue.title, values),
      body: disclosed(playbook, render(playbook.issue.body, values)), form: playbook.issue.form ?? null };
  }
  if (playbook.form) change.form = { url: playbook.form.url };
  if (input.listedInSearch) {
    problems.push({ code: 'duplicate', message: playbook.name + ' already shows this product in its search.' });
  }
  if (playbook.registry?.api === 'mcp-registry') {
    Object.assign(change, mcpRegistryChange(profile, input.entry ?? null, input.pathExists ?? false, problems));
  }
  return { change, problems, duplicates, sections, hash: changeHash(change), write };
}
