export const pressStates = ['draft', 'approved', 'archived'] as const;
export type PressState = typeof pressStates[number];
export const pressStateLabels: Record<PressState, string> = { draft: 'Draft', approved: 'Approved', archived: 'Archived' };

export const pressKinds = [['launch', 'A launch'], ['version', 'A new version'], ['milestone', 'A milestone'],
  ['partnership', 'A partnership'], ['funding', 'Funding'], ['event', 'An event'], ['other', 'Something else']] as const;
export type PressKind = typeof pressKinds[number][0];

export const pressFormats = [['text', 'Plain text'], ['markdown', 'Markdown'], ['html', 'HTML']] as const;
export type PressFormat = typeof pressFormats[number][0];
const formatFiles: Record<PressFormat, { extension: string; mediaType: string }> = {
  text: { extension: 'txt', mediaType: 'text/plain;charset=utf-8' },
  markdown: { extension: 'md', mediaType: 'text/markdown;charset=utf-8' },
  html: { extension: 'html', mediaType: 'text/html;charset=utf-8' },
};

export const pressLimits = { headline: 120, subheading: 300, city: 120, body: 12000, quotes: 5, quoteText: 600, speaker: 120,
  role: 160, evidence: 10, about: 2000, contactName: 120 };

export interface PressQuote {
  text: string;
  speaker: string;
  role: string;
  confirmed: boolean;
}
export interface PressCheck {
  code: string;
  severity: 'blocking' | 'warning';
  message: string;
}
export interface PressRelease {
  id: string;
  state: PressState;
  kind: PressKind;
  headline: string;
  subheading: string | null;
  city: string;
  releaseDate: string | null;
  body: string;
  quotes: PressQuote[];
  evidence: string[];
  about: string;
  contactName: string;
  contactEmail: string | null;
  checks: PressCheck[];
  contentHash: string;
  approved: boolean;
  approvedAt: string | null;
  revision: number;
  createdAt: string;
  updatedAt: string;
}
export interface PressReleaseList {
  releases: PressRelease[];
  total: number;
  counts: Record<PressState, number>;
  limit: number;
  offset: number;
}
export interface PressReleaseExport {
  format: PressFormat;
  approved: boolean;
  contentHash: string;
  content: string;
}

// The form holds text only: an empty optional field means none, and evidence is one address per line.
export interface PressFields {
  kind: PressKind;
  headline: string;
  subheading: string;
  city: string;
  releaseDate: string;
  body: string;
  quotes: PressQuote[];
  evidence: string;
  about: string;
  contactName: string;
  contactEmail: string;
}
export type PressChanges = Partial<Pick<PressRelease, 'kind' | 'headline' | 'subheading' | 'city' | 'releaseDate' | 'body' | 'quotes'
  | 'evidence' | 'about' | 'contactName' | 'contactEmail'>>;

export const emptyQuote: PressQuote = { text: '', speaker: '', role: '', confirmed: false };

export function kindOf(value: string): PressKind {
  const known = pressKinds.find(([kind]) => kind === value);
  if (!known) return 'other';
  return known[0];
}

export function formatOf(value: string): PressFormat {
  const known = pressFormats.find(([format]) => format === value);
  if (!known) return 'text';
  return known[0];
}

export function fieldsOf(release: PressRelease): PressFields {
  return { kind: release.kind, headline: release.headline, subheading: release.subheading ?? '', city: release.city,
    releaseDate: release.releaseDate ?? '', body: release.body, quotes: release.quotes, evidence: release.evidence.join('\n'),
    about: release.about, contactName: release.contactName, contactEmail: release.contactEmail ?? '' };
}

function orNull(value: string) {
  const text = value.trim();
  if (!text) return null;
  return text;
}

// Other words need the speaker's agreement again.
export function changedQuote(quote: PressQuote, change: Partial<PressQuote>): PressQuote {
  const reworded = change.text !== undefined && change.text !== quote.text;
  const next = { ...quote, ...change };
  if (reworded) next.confirmed = false;
  return next;
}

export function pressChanges(release: PressRelease, fields: PressFields): PressChanges {
  const wanted: Required<PressChanges> = { kind: fields.kind, headline: fields.headline.trim(), subheading: orNull(fields.subheading),
    city: fields.city.trim(), releaseDate: orNull(fields.releaseDate), body: fields.body,
    quotes: fields.quotes.filter(quote => quote.text.trim()),
    evidence: fields.evidence.split('\n').map(line => line.trim()).filter(Boolean), about: fields.about.trim(),
    contactName: fields.contactName.trim(), contactEmail: orNull(fields.contactEmail) };
  const changed = Object.entries(wanted).filter(([name, value]) =>
    JSON.stringify(value) !== JSON.stringify(release[name as keyof PressChanges]));
  return Object.fromEntries(changed) as PressChanges;
}

export function pressName(release: Pick<PressRelease, 'headline'>) {
  return release.headline || 'Untitled release';
}

export function pressApproveHint(release: Pick<PressRelease, 'checks'>, unsaved: boolean) {
  if (unsaved) return 'Save your edits first: the checks and the approval cover the saved release.';
  const blocking = release.checks.filter(check => check.severity === 'blocking').length;
  if (blocking === 1) return 'Fix the check marked to fix, then approve.';
  if (blocking > 1) return 'Fix the ' + blocking + ' checks marked to fix, then approve.';
  return null;
}

export function pressFile(release: Pick<PressRelease, 'headline'>, format: PressFormat) {
  const words = release.headline.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 60);
  const { extension, mediaType } = formatFiles[format];
  return { name: 'press-release-' + (words || 'draft') + '.' + extension, mediaType };
}

export function bodyWords(body: string) {
  const count = body.split(/\s+/).filter(Boolean).length;
  if (count === 1) return '1 word';
  return count + ' words';
}
