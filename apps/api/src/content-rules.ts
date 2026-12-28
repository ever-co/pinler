export const headlineMaxLength = 160;
export const briefMaxLength = 5000;
export const slugMaxLength = 100;
export const openHeadlineLimit = 5000;
export const slugPattern = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;

const fourDigitYears = /\b(?:19|20)\d{2}\b/g;
const questionWords = new Set(['how', 'what', 'why', 'when', 'where', 'which', 'who', 'can', 'does', 'do', 'is', 'are',
  'should', 'will']);

export function words(text: string) {
  return text.normalize('NFKC').toLowerCase().replace(/[^\p{L}\p{N}\s]+/gu, ' ').replace(/\s+/g, ' ').trim();
}

// Two headlines that differ only by a year or punctuation are the same topic.
export function textKey(text: string) {
  return words(text.replace(fourDigitYears, ' '));
}

export function slugFor(text: string) {
  const ascii = text.normalize('NFKD').replace(/[̀-ͯ]/g, '').toLowerCase();
  const joined = ascii.replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '');
  return joined.slice(0, slugMaxLength).replace(/-+$/, '');
}

// A term matches whole words only: "ai" does not match "said", and "acme.com" matches "Acme.com review".
export function mentions(text: string, term: string) {
  const needle = words(term);
  if (!needle) return false;
  return (' ' + words(text) + ' ').includes(' ' + needle + ' ');
}

export function firstMention(text: string, terms: string[]) {
  return terms.find(term => mentions(text, term)) ?? null;
}

function capitalized(text: string) {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function englishHeadline(query: string, intent: string | null) {
  const lower = query.toLowerCase();
  const first = lower.split(' ')[0] ?? '';
  const sentence = capitalized(query);
  if (lower.startsWith('how to ')) return sentence;
  if (questionWords.has(first)) return sentence + '?';
  if (/\s(?:vs\.?|versus)\s/.test(lower)) return sentence + ': differences and how to choose';
  if (first === 'best' || first === 'top') return sentence + ', compared';
  if (intent === 'commercial') return sentence + ': what to compare before you choose';
  if (intent === 'transactional') return sentence + ': options and what to check';
  return sentence + ': a practical guide';
}

// A first wording from the query alone. The person, their agent or the writer rewords it before an article exists.
export function headlineFor(keyword: string, intent: string | null, language: string) {
  const query = keyword.trim().replace(/\s+/g, ' ');
  const english = language.toLowerCase().startsWith('en');
  if (!english) return capitalized(query);
  return englishHeadline(query, intent);
}

export interface Candidate {
  kind: string;
  volume: number | null;
  difficulty: number | null;
}

// Monthly searches against difficulty. A query a competitor ranks for and the project does not counts half again.
export function suggestionScore(candidate: Candidate) {
  const volume = candidate.volume ?? 10;
  const difficulty = candidate.difficulty ?? 50;
  const gapWeight = candidate.kind === 'keyword-gap' ? 1.5 : 1;
  return (volume / (difficulty + 10)) * gapWeight;
}
