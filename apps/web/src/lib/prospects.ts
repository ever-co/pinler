import type { PageReading } from './mentions';

export type ProspectReasonKind = 'cited' | 'leaves-you-out' | 'link-gap' | 'ranking-list' | 'imported';
export type ProspectState = 'open' | 'shortlisted' | 'skipped';

export interface ProspectReason {
  kind: ProspectReasonKind;
  detail: string;
  runId: string | null;
  observation: number | null;
  subject?: string | null;
}

export interface ProspectReading extends PageReading {
  language: string | null;
}

export interface Prospect {
  id: string;
  address: string;
  host: string;
  site: boolean;
  title: string | null;
  state: ProspectState;
  skipReason: string | null;
  reasons: ProspectReason[];
  reading: ProspectReading | null;
  createdAt: string;
  updatedAt: string;
}

export interface ProspectList {
  total: number;
  limit: number;
  offset: number;
  counts: Record<ProspectState, number>;
  prospects: Prospect[];
}

export interface ProspectRefresh {
  added: number;
  updated: number;
  leftOut: number;
}

export interface ProspectImport {
  added: number;
  updated: number;
  refused: { line: string; reason: string }[];
}

export interface OutreachTargeting {
  revision: number;
  skipReasons: ProspectReasonKind[];
  languages: string[];
  blockedDomains: string[];
  updatedAt: string | null;
}

export interface BlockedDomains {
  domains: string[];
  skipped?: number;
}

export const prospectLimits = { imports: 200, note: 300, skipReason: 300, languages: 20, blockedDomains: 500 };
export const prospectStates: ProspectState[] = ['open', 'shortlisted', 'skipped'];
export const stateLabels: Record<ProspectState, string> = { open: 'Open', shortlisted: 'Shortlisted', skipped: 'Skipped' };
export const reasonLabels: Record<ProspectReasonKind, string> = {
  cited: 'Cited by answers',
  'leaves-you-out': 'Leaves you out',
  'link-gap': 'Links to a competitor',
  'ranking-list': 'Ranks as a list',
  imported: 'Imported',
};
export const reasonKinds = Object.keys(reasonLabels) as ProspectReasonKind[];
// "Leaves you out" follows the reading of a page found for another reason, so the targeting cannot leave it out.
export const targetingKinds = reasonKinds.filter(kind => kind !== 'leaves-you-out');

function countOf(count: number, one: string, many: string) {
  if (count === 1) return count + ' ' + one;
  return count + ' ' + many;
}

export function refreshLine(result: ProspectRefresh) {
  const nothing = !result.added && !result.updated && !result.leftOut;
  if (nothing) {
    return 'No new prospects. Pinler finds them in the pages answers cite, link gap runs and search result runs: '
      + 'run more of those, then look again.';
  }
  const lines: string[] = [];
  if (result.added) lines.push('Found ' + countOf(result.added, 'new prospect', 'new prospects') + '.');
  if (result.updated) lines.push(countOf(result.updated, 'known prospect has', 'known prospects have') + ' a new reason or reading.');
  if (result.leftOut) {
    lines.push('Skipped ' + countOf(result.leftOut, 'open prospect', 'open prospects')
      + ' your targeting leaves out.');
  }
  return lines.join(' ');
}

export function importLine(result: ProspectImport) {
  const parts: string[] = [];
  if (result.added) parts.push('Added ' + countOf(result.added, 'prospect', 'prospects') + '.');
  if (result.updated) parts.push(countOf(result.updated, 'address was', 'addresses were') + ' already a prospect.');
  if (result.refused.length) parts.push('Refused ' + countOf(result.refused.length, 'line', 'lines') + ':');
  if (!parts.length) return 'Nothing to import.';
  return parts.join(' ');
}

// Language codes typed with commas or spaces, kept once each in lower case.
export function languageList(text: string) {
  const codes = text.split(/[\s,]+/).map(code => code.trim().toLowerCase()).filter(Boolean);
  return [...new Set(codes)];
}

export function languageProblem(codes: string[]) {
  const unreadable = codes.find(code => !/^[a-z]{2,3}$/.test(code));
  if (unreadable) return 'Give each language as its two or three letter code, such as en or fr. "' + unreadable + '" is not one.';
  if (codes.length > prospectLimits.languages) return 'Keep 20 languages at most.';
  return null;
}

export function languageLine(reading: ProspectReading) {
  const found = reading.state === 'found';
  if (!found || !reading.language) return null;
  return 'Written in ' + reading.language + '.';
}

export function prospectName(prospect: Prospect) {
  if (prospect.title) return prospect.title;
  if (prospect.site) return prospect.host;
  return prospect.address.replace(/^https?:\/\//, '');
}

const movedVerbs: Record<ProspectState, string> = { open: 'Reopened', shortlisted: 'Shortlisted', skipped: 'Skipped' };

// A prospect whose state changed leaves the list being shown, so the panel says where it went.
export function movedLine(prospect: Prospect) {
  return movedVerbs[prospect.state] + ' ' + prospectName(prospect) + '. It is under ' + stateLabels[prospect.state]
    + ' now.';
}

export function prospectsQuery(state: ProspectState, reason: '' | ProspectReasonKind, limit: number, offset: number) {
  const query = new URLSearchParams({ state, limit: String(limit), offset: String(offset) });
  if (reason) query.set('reason', reason);
  return query.toString();
}
