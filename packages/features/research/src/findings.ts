// SPDX-License-Identifier: Apache-2.0
// What a run found, made ready to read: the details of a finding as plain pairs, the passage a citation stands on, the
// figures of the supplier's index, and the rows of the file a person saves.
import type { Observation, Run } from '@ever-pinler/runtime-api-client/api';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';

/** A finding with its place in the run. The place is its number on the page, counted from 1. */
export interface Finding {
  number: number;
  observation: Observation;
}

export function findingsOf(observations: readonly Observation[]): Finding[] {
  return observations.map((observation, place) => ({ number: place + 1, observation }));
}

/** What the ids of findings start with. A page with more than one set of findings names each after what it belongs to. */
export const findingPrefix = (of = '') => `${of}finding-`;

/** The id of a finding on the page, which the marks of a recommendation name after `#`. */
export const findingId = (number: number, of = '') => `${findingPrefix(of)}${number}`;

const oldFinding = /^#(?:run|(brief))-(.+)-observation-(\d+)$/;

/** What stands after `#` now for an address of the old app, which named the run and counted its findings from 0. */
export function presentFragment(hash: string): string {
  const [whole, brief, id, place] = oldFinding.exec(hash) ?? [];
  if (!whole) return hash;
  return `#${findingId(Number(place) + 1, brief && `brief-${id}-`)}`;
}

/** The numbers of the findings a recommendation stands on, each once and only those that exist. */
export function evidenceOf(evidence: readonly number[], findings: number): number[] {
  return [...new Set(evidence)].filter((place) => Number.isInteger(place) && place >= 0 && place < findings).map((place) => place + 1);
}

/** A detail of a finding as a label and a value a person reads, never as raw JSON. */
export interface Pair {
  label: string;
  value: string;
}

/** Short forms people know in capitals. */
const capitals = new Set(['ai', 'api', 'cpc', 'ctr', 'id', 'seo', 'serp', 'url', 'usd']);

/** The name of a member as words: `aiSearchVolume` reads "AI search volume". */
export function wordsOf(member: string): string {
  const words = member
    .replaceAll(/([a-z0-9])([A-Z])/g, '$1 $2')
    .toLowerCase()
    .split(/[-_\s]+/)
    .map((word) => (capitals.has(word) ? word.toUpperCase() : word))
    .join(' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
}

function valueText(value: unknown): string | undefined {
  if (value === null || value === undefined || value === '') return undefined;
  if (typeof value === 'number') return inBrowserLanguage.number(value);
  if (typeof value === 'string' || typeof value === 'boolean') return String(value);
  if (!Array.isArray(value)) return undefined;
  const parts = value.map(valueText).filter((part) => part !== undefined);
  return parts.length > 0 ? parts.join(', ') : undefined;
}

const isGroup = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === 'object' && !Array.isArray(value);

/** The members of a value as entries: a list of groups counts them, so "Passages 2 · Quote" names the second one. */
function membersOf(value: unknown, label: string): Pair[] {
  if (isGroup(value)) return pairsOf(value, label);
  if (Array.isArray(value) && value.some(isGroup)) {
    return value.flatMap((entry, place) => membersOf(entry, `${label} ${place + 1}`));
  }
  const text = valueText(value);
  return text === undefined ? [] : [{ label, value: text }];
}

/** Details as pairs, in their order. A nested group names its members after its own name. */
export function pairsOf(details: Readonly<Record<string, unknown>> | undefined, group = ''): Pair[] {
  return Object.entries(details ?? {}).flatMap(([member, value]) => {
    const label = group ? `${group} · ${wordsOf(member)}` : wordsOf(member);
    return membersOf(value, label);
  });
}

/** How a supplier tied a source to its answer, by the words the server keeps for it. */
export const passageKinds = ['provider-span', 'provider-block', 'provider-marker', 'markdown-link', 'source-list'] as const;
export type PassageKind = (typeof passageKinds)[number];

export interface Citation {
  relationship: 'project' | 'competing' | 'other';
  domain?: string;
  /** How the source is tied to the answer, or nothing when no passage was kept. */
  passage?: PassageKind;
  /** The number the answer itself gives the source. */
  sourceNumber?: number;
  quotes: string[];
  /** How many passages matched, when more than those kept. */
  matching?: number;
  excerpt?: string;
}

function relationshipOf(details: Readonly<Record<string, unknown>>): Citation['relationship'] {
  if (details.relationship === 'project' || details.owned === true) return 'project';
  return details.relationship === 'competing' ? 'competing' : 'other';
}

function quotesOf(passages: readonly unknown[]): string[] {
  return passages.flatMap((passage) => (isGroup(passage) && typeof passage.quote === 'string' && passage.quote ? [passage.quote] : []));
}

/** What a citation says of its source, from the details the server keeps. */
export function citationOf({ value, url, details = {} }: Observation): Citation {
  const passages = Array.isArray(details.passages) ? details.passages : [];
  const passage = passageKinds.find((kind) => kind === details.attachment);
  const first: unknown = passages[0];
  const number = isGroup(first) ? first.referenceNumber : undefined;
  const isNumbered = passage === 'provider-marker' && typeof number === 'number' && Number.isSafeInteger(number) && number > 0;
  const quotes = quotesOf(passages);
  const count = details.passageCount;
  return {
    relationship: relationshipOf(details),
    domain: typeof details.matchedDomain === 'string' ? details.matchedDomain : undefined,
    passage,
    sourceNumber: isNumbered ? number : undefined,
    quotes,
    matching: typeof count === 'number' && count > quotes.length ? count : undefined,
    excerpt: value && value !== url ? String(value) : undefined,
  };
}

/** The kinds of findings that come from the index of answers a supplier keeps. */
export type IndexKind = 'domain' | 'month' | 'receipt';

export function indexKindOf({ kind, details }: Observation): IndexKind | undefined {
  if (kind === 'market-source-domain') return 'domain';
  if (kind === 'market-mention-month') return 'month';
  if (kind === 'collection-receipt' && details?.scope === 'supplier-answer-index') return 'receipt';
  return undefined;
}

/** A count of the index, or nothing when the supplier reported none. */
export function countOf(value: unknown): string | undefined {
  const isCount = typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
  return isCount ? inBrowserLanguage.number(value) : undefined;
}

/** The answer engine an index was read for, as the supplier names it. */
export function platformOf(details: Observation['details']): string | undefined {
  const platform = details?.platform;
  return typeof platform === 'string' ? platform : undefined;
}

/** So many findings read better as a table than one under the other. */
const enoughForTable = 5;

/** Findings that are figures, some of which the supplier may not have reported, can stand in a table. */
export function isTable(findings: readonly Finding[]): boolean {
  const isFigure = ({ observation }: Finding) => {
    const isNumberOrGap = typeof observation.value === 'number' || observation.value === null;
    return isNumberOrGap && indexKindOf(observation) === undefined && observation.kind !== 'citation';
  };
  const hasNumber = findings.some(({ observation }) => typeof observation.value === 'number');
  return findings.length >= enoughForTable && hasNumber && findings.every(isFigure);
}

/** A member of the details with plain values, as a column of the table. */
export interface DetailColumn {
  member: string;
  isNumber: boolean;
  /** The same value in every row tells nothing between them, so the column waits in the picker of the table. */
  isSame: boolean;
}

const isPlain = (value: unknown) => ['string', 'number', 'boolean'].includes(typeof value);

export function detailColumnsOf(findings: readonly Finding[]): DetailColumn[] {
  const all = findings.map(({ observation }) => observation.details ?? {});
  const members = [...new Set(all.flatMap((details) => Object.keys(details)))];
  return members.flatMap((member) => {
    const values = all.map((details) => details[member]).filter((value) => value !== undefined && value !== null && value !== '');
    if (values.length === 0 || !values.every(isPlain)) return [];
    const isSame = new Set(values).size === 1 && values.length === findings.length;
    return [{ member, isNumber: values.every((value) => typeof value === 'number'), isSame }];
  });
}

const fileColumns = ['run_id', 'provider', 'operation', 'started_at', 'evidence_number', 'kind', 'label', 'value', 'source_url', 'details_json'];

/** The rows of the file of a run, with the columns the old app wrote. */
export function fileRowsOf(run: Pick<Run, 'id' | 'providerId' | 'capability' | 'createdAt' | 'observations'>): (string | number | null | undefined)[][] {
  const rows = findingsOf(run.observations).map(({ number, observation }) => [
    run.id,
    run.providerId,
    run.capability,
    run.createdAt,
    number,
    observation.kind,
    observation.label,
    observation.value,
    observation.url,
    observation.details ? JSON.stringify(observation.details) : '',
  ]);
  return [fileColumns, ...rows];
}
