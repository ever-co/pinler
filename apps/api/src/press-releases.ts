import { createHash } from 'node:crypto';
import { quotedPassages } from './pitches.js';

export const pressReleaseKinds = ['launch', 'version', 'milestone', 'partnership', 'funding', 'event', 'other'] as const;
export type PressReleaseKind = (typeof pressReleaseKinds)[number];
export const pressReleaseStates = ['draft', 'approved', 'archived'] as const;
export type PressReleaseState = (typeof pressReleaseStates)[number];
export const pressReleaseFormats = ['markdown', 'html', 'text'] as const;
export type PressReleaseFormat = (typeof pressReleaseFormats)[number];

export const pressReleaseLimits = { headline: 200, subheading: 300, city: 120, body: 12_000, quotes: 5, quoteText: 600,
  speaker: 120, role: 160, evidence: 10, about: 2000, contactName: 120, perProject: 200 };
export const headlineLength = 120;
export const bodyWords = { min: 200, max: 800 };

export interface PressQuote {
  text: string;
  speaker: string;
  role: string;
  // The person says the speaker agreed to these exact words.
  confirmed: boolean;
}

export interface PressReleaseContent {
  kind: PressReleaseKind;
  headline: string;
  subheading: string | null;
  city: string;
  // The day on the date line, as YYYY-MM-DD.
  releaseDate: string | null;
  body: string;
  quotes: PressQuote[];
  // Pages that back the announcement. They are for the editor and stay out of the text.
  evidence: string[];
  about: string;
  contactName: string;
  contactEmail: string | null;
}

export interface PressReleaseCheck {
  code: string;
  severity: 'blocking' | 'warning';
  message: string;
}

// Editors ask for proof of these before they print them.
const provenKinds: PressReleaseKind[] = ['partnership', 'funding'];
const bigClaim = /\b(?:the\s+(?:first|best|leading|largest|fastest|only)|world(?:'|’)?s\s+\w+|world[- ]class|industry[- ]leading|revolutionary|groundbreaking|unrivall?ed)\b/i;

function shortText(value: unknown, max: number) {
  if (typeof value !== 'string') return null;
  const text = value.trim();
  if (text.length > max) return null;
  return text;
}

type ReadQuotes = { quotes: PressQuote[]; problem: null } | { quotes: null; problem: string };

// A quote may still miss its speaker while the release is a draft. The checks hold the approval until it has one.
export function pressQuotes(items: Record<string, unknown>[]): ReadQuotes {
  const quotes: PressQuote[] = [];
  for (const item of items) {
    const text = shortText(item.text, pressReleaseLimits.quoteText);
    const speaker = shortText(item.speaker ?? '', pressReleaseLimits.speaker);
    const role = shortText(item.role ?? '', pressReleaseLimits.role);
    if (!text) return { quotes: null, problem: 'Give each quote a text of up to ' + pressReleaseLimits.quoteText + ' characters.' };
    const unreadable = speaker === null || role === null;
    if (unreadable) {
      return { quotes: null, problem: 'Keep a speaker under ' + pressReleaseLimits.speaker + ' characters and a role under '
        + pressReleaseLimits.role + '.' };
    }
    quotes.push({ text, speaker, role, confirmed: item.confirmed === true });
  }
  return { quotes, problem: null };
}

function wordCount(text: string) {
  return text.split(/\s+/).filter(Boolean).length;
}

function blocking(code: string, message: string): PressReleaseCheck {
  return { code, severity: 'blocking', message };
}

function warning(code: string, message: string): PressReleaseCheck {
  return { code, severity: 'warning', message };
}

function headlineChecks(headline: string) {
  const length = headline.trim().length;
  if (!length) return [blocking('missing-headline', 'Write a headline.')];
  if (length <= headlineLength) return [];
  return [blocking('long-headline', 'The headline has ' + length + ' characters. Keep it to ' + headlineLength
    + ', since outlets cut longer ones.')];
}

function datelineChecks(content: PressReleaseContent) {
  const missing: string[] = [];
  if (!content.city.trim()) missing.push('the city');
  if (!content.releaseDate) missing.push('the release date');
  if (!missing.length) return [];
  return [blocking('missing-dateline', 'Add ' + missing.join(' and ') + '. A release opens with both.')];
}

function bodyChecks(body: string) {
  const count = wordCount(body);
  if (!count) return [blocking('missing-body', 'Write the announcement.')];
  const checks: PressReleaseCheck[] = [];
  const loose = quotedPassages(body)[0];
  if (loose) {
    checks.push(blocking('quote-in-body', 'The text quotes "' + loose + '" without saying who said it. Move it to Quotes '
      + 'and name the speaker.'));
  }
  const usual = count >= bodyWords.min && count <= bodyWords.max;
  if (!usual) {
    checks.push(warning('body-length', 'The text has ' + count + ' words. Most outlets expect ' + bodyWords.min + ' to '
      + bodyWords.max + '.'));
  }
  return checks;
}

function quoteChecks(quotes: PressQuote[]) {
  const checks: PressReleaseCheck[] = [];
  for (const quote of quotes) {
    const named = Boolean(quote.speaker.trim() && quote.role.trim());
    if (!named) {
      checks.push(blocking('quote-without-speaker', 'Say who said "' + quote.text + '", with their name and role.'));
      continue;
    }
    if (!quote.confirmed) {
      checks.push(blocking('quote-not-confirmed', 'Confirm that ' + quote.speaker + ' agreed to be quoted with these words.'));
    }
  }
  return checks;
}

function closingChecks(content: PressReleaseContent) {
  const checks: PressReleaseCheck[] = [];
  if (!content.about.trim()) {
    checks.push(blocking('missing-about', 'Add the paragraph about your product or company that closes the release.'));
  }
  const reachable = Boolean(content.contactName.trim() && content.contactEmail);
  if (!reachable) checks.push(blocking('missing-contact', 'Add a press contact with a name and an e-mail address.'));
  return checks;
}

function evidenceChecks(content: PressReleaseContent) {
  if (content.evidence.length) return [];
  if (provenKinds.includes(content.kind)) {
    return [blocking('missing-evidence', 'Add a page that confirms the ' + content.kind + '. Outlets ask for proof of one.')];
  }
  const claim = bigClaim.exec(content.headline + '\n' + content.body);
  if (!claim) return [];
  return [warning('unsupported-claim', 'The release says "' + claim[0] + '". Add a page that supports it or take it out.')];
}

// Blocking checks hold the approval. Warnings are shown and left to the person.
export function pressReleaseChecks(content: PressReleaseContent): PressReleaseCheck[] {
  const checks = [...headlineChecks(content.headline), ...datelineChecks(content), ...bodyChecks(content.body),
    ...quoteChecks(content.quotes), ...closingChecks(content), ...evidenceChecks(content)];
  const holding = checks.filter(check => check.severity === 'blocking');
  const advice = checks.filter(check => check.severity === 'warning');
  return [...holding, ...advice];
}

export function blockingPressReleaseChecks(checks: PressReleaseCheck[]) {
  return checks.filter(check => check.severity === 'blocking');
}

// The approval binds this hash, so any change to the release needs a new one.
export function pressReleaseHash(content: PressReleaseContent) {
  const quotes = content.quotes.map(quote => [quote.text, quote.speaker, quote.role, quote.confirmed]);
  const fields = [content.kind, content.headline, content.subheading, content.city, content.releaseDate, content.body, quotes,
    content.evidence, content.about, content.contactName, content.contactEmail];
  return createHash('sha256').update(JSON.stringify(fields)).digest('hex');
}

const longDate = new Intl.DateTimeFormat('en-US', { dateStyle: 'long', timeZone: 'UTC' });

function dateline(content: PressReleaseContent) {
  const parts: string[] = [];
  if (content.city.trim()) parts.push(content.city.trim().toUpperCase());
  if (content.releaseDate) parts.push(longDate.format(new Date(content.releaseDate + 'T00:00:00Z')));
  return parts.join(', ');
}

function attribution(quote: PressQuote) {
  return [quote.speaker.trim(), quote.role.trim()].filter(Boolean).join(', ');
}

interface PressReleaseParts {
  headline: string;
  subheading: string | null;
  paragraphs: string[];
  about: string;
  contact: string;
}

function parts(content: PressReleaseContent): PressReleaseParts {
  const [opening = '', ...rest] = content.body.trim().split(/\n\s*\n/).map(paragraph => paragraph.trim());
  const lead = [dateline(content), opening].filter(Boolean).join(': ');
  const quotes = content.quotes.map(quote => '"' + quote.text.trim() + '" (' + attribution(quote) + ')');
  const contact = [content.contactName.trim(), content.contactEmail].filter(Boolean).join(', ');
  return { headline: content.headline.trim(), subheading: content.subheading?.trim() || null,
    paragraphs: [lead, ...rest, ...quotes].filter(Boolean), about: content.about.trim(), contact };
}

export function pressReleaseText(content: PressReleaseContent) {
  const release = parts(content);
  const blocks = [release.headline, release.subheading, ...release.paragraphs];
  if (release.about) blocks.push('About\n' + release.about);
  if (release.contact) blocks.push('Press contact\n' + release.contact);
  return blocks.filter(Boolean).join('\n\n') + '\n';
}

// Characters that would turn the person's own words into Markdown formatting.
function markdownText(text: string) {
  return text.replace(/([\\`*_[\]<>])/g, '\\$1').replace(/^(\s*)([#+-]|\d+\.)(?=\s)/gm, '$1\\$2');
}

export function pressReleaseMarkdown(content: PressReleaseContent) {
  const release = parts(content);
  const blocks = ['# ' + markdownText(release.headline)];
  if (release.subheading) blocks.push('*' + markdownText(release.subheading) + '*');
  blocks.push(...release.paragraphs.map(markdownText));
  if (release.about) blocks.push('## About', markdownText(release.about));
  if (release.contact) blocks.push('## Press contact', markdownText(release.contact));
  return blocks.join('\n\n') + '\n';
}

const htmlEntities: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', '\'': '&#39;' };

function htmlText(text: string) {
  return text.replace(/[&<>"']/g, character => htmlEntities[character]!);
}

function htmlParagraph(text: string) {
  return '<p>' + htmlText(text).replace(/\n/g, '<br>') + '</p>';
}

export function pressReleaseHtml(content: PressReleaseContent) {
  const release = parts(content);
  const lines = ['<h1>' + htmlText(release.headline) + '</h1>'];
  if (release.subheading) lines.push('<p><em>' + htmlText(release.subheading) + '</em></p>');
  lines.push(...release.paragraphs.map(htmlParagraph));
  if (release.about) lines.push('<h2>About</h2>', htmlParagraph(release.about));
  if (release.contact) lines.push('<h2>Press contact</h2>', htmlParagraph(release.contact));
  return lines.join('\n') + '\n';
}
