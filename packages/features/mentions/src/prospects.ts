// SPDX-License-Identifier: Apache-2.0
// The prospects of a project: their states, why each was found, and what a search, an import and a change say.
import type {
  OutreachTargetingInput,
  Prospect,
  ProspectImport,
  ProspectReading,
  ProspectReasonKind,
  ProspectRefresh,
} from '@ever-pinler/runtime-api-client/api';
import { readingLines } from './pages.ts';
import { text } from './texts/texts.ts';

export type ProspectState = Prospect['state'];

export const prospectLimits = { imports: 200, note: 300, skipReason: 300, languages: 20 };

export const prospectStates: readonly ProspectState[] = ['open', 'shortlisted', 'skipped'];
export const stateOf = (value: string) => prospectStates.find((state) => state === value) ?? 'open';
export const stateLabel = (state: ProspectState) => text(`state.${state}`);

/** The reasons a person can leave out. */
export type TargetingReason = OutreachTargetingInput['skipReasons'][number];

export const reasonKinds: readonly ProspectReasonKind[] = ['cited', 'leaves-you-out', 'link-gap', 'ranking-list', 'imported'];
/** "Leaves you out" follows the reading of a page found for another reason, so the targeting cannot leave it out. */
export const targetingKinds: readonly TargetingReason[] = ['cited', 'link-gap', 'ranking-list', 'imported'];
/** The kind of reason a list is limited to, or nothing for every reason. */
export const reasonOf = (value: string) => reasonKinds.find((kind) => kind === value);
export const reasonLabel = (kind: ProspectReasonKind) => text(`reason.${kind}`);

export function refreshLine({ added, updated, leftOut }: ProspectRefresh): string {
  const parts = [
    added > 0 ? text('found', { count: added }) : '',
    updated > 0 ? text('renewed', { count: updated }) : '',
    leftOut > 0 ? text('leftOut', { count: leftOut }) : '',
  ];
  return parts.filter(Boolean).join(' ') || text('nothingFound');
}

export function importLine({ added, updated, refused }: ProspectImport): string {
  const parts = [
    added > 0 ? text('addedProspects', { count: added }) : '',
    updated > 0 ? text('alreadyProspects', { count: updated }) : '',
    refused.length > 0 ? text('refusedLines', { count: refused.length }) : '',
  ];
  return parts.filter(Boolean).join(' ') || text('nothingToImport');
}

/** What keeps pasted addresses from being sent, or nothing. */
export function importProblem(addresses: readonly string[]): string | undefined {
  if (addresses.length === 0) return text('pasteOne');
  const extra = addresses.length - prospectLimits.imports;
  if (extra > 0) return text('tooManyAddresses', { extra });
  return undefined;
}

/** Language codes typed with commas or spaces, kept once each in lower case. */
export function languageList(typed: string): string[] {
  const codes = typed.toLowerCase().split(/[\s,]+/).filter(Boolean);
  return [...new Set(codes)];
}

export function languageProblem(codes: readonly string[]): string | undefined {
  const unreadable = codes.find((code) => !/^[a-z]{2,3}$/.test(code));
  if (unreadable !== undefined) return text('notALanguage', { code: unreadable });
  if (codes.length > prospectLimits.languages) return text('tooManyLanguages');
  return undefined;
}

export function languageLine(reading: ProspectReading): string | undefined {
  if (reading.state !== 'found' || !reading.language) return undefined;
  return text('writtenIn', { language: reading.language });
}

/** What the last reading of a prospect found, with the language of the page at the end. */
export function prospectLines(reading: ProspectReading, address: string): string[] {
  const language = languageLine(reading);
  const lines = readingLines(reading, address);
  return language ? [...lines, language] : lines;
}

/** A prospect by its title, its site, or its address without the scheme. */
export function prospectName(prospect: Pick<Prospect, 'title' | 'site' | 'host' | 'address'>): string {
  if (prospect.title) return prospect.title;
  if (prospect.site) return prospect.host;
  return prospect.address.replace(/^https?:\/\//, '');
}

/** A prospect whose state changed leaves the list in view, so the panel says where it went. */
export function movedLine(prospect: Prospect): string {
  return text(`moved.${prospect.state}`, { name: prospectName(prospect), state: stateLabel(prospect.state) });
}
