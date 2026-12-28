import { createHash } from 'node:crypto';
import { isUUID } from 'class-validator';
import { isRoleAddress, matchesHost, type ContactPoint } from '@ever-pinler/providers';
import { words } from './content-rules.js';
import { blockedBy, type ProspectReading, type ProspectReason, type ProspectState } from './prospects.js';

export const pitchKinds = ['link-mention', 'add-to-list', 'update-cited-page', 'suggest-resource'] as const;
export type PitchKind = (typeof pitchKinds)[number];
export const pitchStates = ['draft', 'approved', 'sent', 'skipped'] as const;
export type PitchState = (typeof pitchStates)[number];
export const openPitchStates: PitchState[] = ['draft', 'approved'];
export const pitchOrigins = ['person', 'agent', 'pinler'] as const;
export type PitchOrigin = (typeof pitchOrigins)[number];
export const pitchSendRoutes = ['mail-app', 'copy', 'agent'] as const;
export type PitchSendRoute = (typeof pitchSendRoutes)[number];
export const pitchWriteStates = ['queued', 'running', 'done', 'failed'] as const;
export type PitchWriteState = (typeof pitchWriteStates)[number];
export type ConsentRegion = 'uk' | 'ca';
export type ContactsState = 'found' | 'gone' | 'unreadable';

export const pitchLimits = { subject: 200, body: 5000, recipientName: 120, senderName: 120, company: 120,
  postalAddress: 300, optOut: 300, skipReason: 300, note: 300, pageText: 24_000 };
export const mailtoMaxLength = 1800;
export const longPitchWords = 180;
const minQuoteWords = 4;

export const defaultOptOut = 'If you would rather not hear from me about this, reply and I will not write again.';

export interface PitchCheck {
  code: string;
  severity: 'blocking' | 'warning';
  message: string;
}

export interface OutreachSender {
  name: string;
  company: string | null;
  postalAddress: string | null;
  optOut: string | null;
}

// What the approval covers: the recipient, the message and the page it proposes.
export interface PitchDraft {
  to: string | null;
  subject: string;
  body: string;
  footer: string;
  targetUrl: string;
}

export interface PitchContext {
  // The project's own sites, the domain and the product website: the pitch must link one of them.
  ownHosts: string[];
  // The site of the page the pitch is about.
  prospectHost: string;
  // The page as Pinler read it when the pitch was prepared, or null when it could not be read.
  pageText: string | null;
  // Everything the product profile says, so a figure in the pitch can be traced to it.
  profileText: string;
  sender: OutreachSender | null;
  consentRegion: ConsentRegion | null;
}

// Which checks apply: a follow-up or an answer need not link the project's pages again.
export interface PitchCheckRules {
  ownLink: boolean;
}

export interface PitchHandoff {
  to: string | null;
  subject: string;
  text: string;
  mailto: string | null;
}

// Quotes of any length in double quotes of each style, and in typographic single quotes, where a ’ before a letter is
// an apostrophe. A straight double quote opens only before a word and closes only after one, so an inch mark such as
// 27" pairs with nothing. Plain apostrophes are never quotes.
const quoted = new RegExp(['“([^“”]{8,})”', '„([^„“”]{8,})[“”]', '«([^«»]{8,})»',
  '(?<![\\p{L}\\p{N}])"(?=\\S)([^"]{8,})(?<=\\S)"(?![\\p{L}\\p{N}])',
  '(?<![\\p{L}\\p{N}])‘((?:[^‘’]|’(?=\\p{L})){8,})’(?!\\p{L})'].join('|'), 'gu');
const webLink = /\bhttps?:\/\/[^\s<>"'()[\]{}]+/gi;
const trailingPunctuation = /[.,;:!?]+$/;
const figure = /\d+(?:[.,]\d+)?\s?%|[$€£¥]\s?\d+(?:[.,]\d+)?|\b\d+(?:[.,]\d+)?\s?(?:percent|thousand|million|billion)\b/gi;
const number = /\d+(?:[.,]\d+)?/;
// An offer of money for the mention: paying for a link, a mention or a placement, an amount offered, or a sponsored
// post. Product wording such as "does not charge a fee per booking" or "compensation reports" offers nothing.
const placement = /(?:(?:a|an|the|your|this|that|each|every|one)\s+)?/.source
  + /(?:(?:back)?links?|mentions?|placements?|inclusion|(?:guest|sponsored)\s+posts?)\b/.source;
const amount = /(?:[$€£¥]\s?\d|\b\d[\d,.]*\s?(?:[$€£¥]|(?:usd|eur|gbp|dollars?|euros?|pounds?)\b))/.source;
const paymentOffers = [
  /\b(?:we|i)(?:'ll|'d|'re|'m|\s+will|\s+would|\s+can|\s+could|\s+are|\s+am)/.source
    + /(?:\s+(?:be\s+)?(?:happy|willing|glad|able)\s+to)?\s+(?:pay|compensate)\b(?!\s+(?:attention|tribute))/.source,
  /\b(?:can|could|may|shall)\s+(?:we|i)\s+(?:pay|compensate)\b/.source,
  /\bpay\s+you\s+to\b/.source,
  /\bpa(?:y|id|ying)\s+(?:\S+\s+){0,3}?for\s+/.source + placement,
  /\boffer(?:ing)?\s+(?:you\s+)?/.source + amount,
  /\boffer(?:ing)?\s+(?:you\s+)?(?:(?:a|an|some)\s+)?(?:fee|payment|compensation|commission|money)\b/.source,
  /\b(?:fee|payment|compensation|commission|money)\s+(?:\S+\s+){0,2}?(?:for|in\s+exchange\s+for|in\s+return\s+for)\s+/.source
    + placement,
  /\bpaid\s+(?:(?:back)?links?|mentions?|placements?|posts?|articles?)\b/.source,
  /\bsponsorship\b/.source,
  /\bsponsor(?:ed|ing)?\s+(?:(?:a|an|the|your|this)\s+)?/.source
    + /(?:posts?|links?|content|articles?|placements?|mentions?|reviews?|newsletters?|episodes?)\b/.source,
  /\bin\s+exchange\s+for\s+(?:a\s+)?(?:payment|money|fee)\b/.source,
];
const paymentOffer = new RegExp(paymentOffers.join('|'), 'i');
const typographicApostrophes = /[‘’ʼ]/g;
const languageTag = /<html\b[^>]*?\blang\s*=\s*["']?([a-z]{2,3}(?:[-_][a-z0-9]+)*)/i;

// The kind of request that fits why the page was found.
export function defaultPitchKind(reasons: ProspectReason[], reading: ProspectReading | null): PitchKind {
  const kinds = reasons.map(reason => reason.kind);
  if (kinds.includes('ranking-list')) return 'add-to-list';
  const namesWithoutLink = reading?.mentionsProduct === true && reading.linksProduct === false;
  if (namesWithoutLink) return 'link-mention';
  if (kinds.includes('cited')) return 'update-cited-page';
  return 'suggest-resource';
}

// A pitch is approved, handed off, written or recorded as sent only while its page stays shortlisted and its site
// is not blocked.
export function pitchRefusal(prospect: { state: ProspectState; host: string }, blocked: string[]) {
  if (prospect.state !== 'shortlisted') {
    return 'This prospect is no longer shortlisted. Shortlist it again under Prospects, or skip this pitch.';
  }
  const site = blockedBy(prospect.host, blocked);
  if (site) return 'You blocked ' + site + '. Unblock it under Blocked sites first, or skip this pitch.';
  return null;
}

export function footerText(sender: OutreachSender | null) {
  if (!sender) return '';
  let signature = sender.name;
  if (sender.company) signature += ', ' + sender.company;
  const lines = [signature, sender.postalAddress, sender.optOut];
  return lines.filter(line => line?.trim()).join('\n');
}

export function pitchText(draft: Pick<PitchDraft, 'body' | 'footer'>) {
  const body = draft.body.trim();
  if (!draft.footer) return body;
  return body + '\n\n' + draft.footer;
}

// The approval binds this hash, so changing the recipient, the text, the footer or the proposed page needs a new one.
export function pitchHash(draft: PitchDraft) {
  const fields = [draft.to, draft.subject, draft.body, draft.footer, draft.targetUrl];
  return createHash('sha256').update(JSON.stringify(fields)).digest('hex');
}

export function pageLanguageTag(html: string) {
  const match = languageTag.exec(html);
  if (!match) return null;
  return match[1]!.toLowerCase().replace('_', '-');
}

// Sites where an e-mail to one person needs more care: UK rules on e-mail to sole traders, and Canada's anti-spam law.
export function consentRegion(host: string, tag: string | null): ConsentRegion | null {
  const ukHost = host.endsWith('.uk');
  const ukTag = tag === 'en-gb';
  if (ukHost || ukTag) return 'uk';
  const canadianHost = host.endsWith('.ca');
  const canadianTag = tag === 'en-ca' || tag === 'fr-ca';
  if (canadianHost || canadianTag) return 'ca';
  return null;
}

// The address a pitch goes to by default: one the page itself shows, before one found on the contact page.
export function defaultRecipient(contacts: ContactPoint[], pageAddress: string) {
  const addresses = contacts.filter(contact => contact.kind === 'email');
  const onPage = addresses.find(contact => contact.page === pageAddress);
  return onPage ?? addresses[0] ?? null;
}

export function quotedPassages(body: string) {
  const passages: string[] = [];
  for (const match of body.matchAll(quoted)) {
    const inside = match.slice(1).find(group => group !== undefined)!;
    const passage = inside.trim();
    const long = words(passage).split(' ').length >= minQuoteWords;
    if (long) passages.push(passage);
  }
  return passages;
}

export function linksInText(body: string) {
  return [...body.matchAll(webLink)].map(match => match[0].replace(trailingPunctuation, ''));
}

function linkHost(link: string) {
  const url = URL.parse(link);
  if (!url) return null;
  return url.hostname.toLowerCase().replace(/^www\./, '');
}

function quoteChecks(body: string, pageText: string | null): PitchCheck[] {
  const passages = quotedPassages(body);
  if (!passages.length) return [];
  if (pageText === null) {
    return [{ code: 'page-unread', severity: 'blocking', message: 'Pinler could not read the page, so it cannot check '
      + 'the quotes. Prepare the pitch again to read the page once more, or take the quotes out.' }];
  }
  const page = ' ' + words(pageText) + ' ';
  const missing = passages.filter(passage => !page.includes(' ' + words(passage) + ' '));
  return missing.map(passage => ({ code: 'quote-not-on-page', severity: 'blocking' as const,
    message: 'This quote is not on the page: "' + passage + '". Quote the page word for word or rephrase it.' }));
}

function linkChecks(draft: PitchDraft, context: PitchContext, rules: PitchCheckRules): PitchCheck[] {
  const checks: PitchCheck[] = [];
  const hosts = linksInText(draft.body).map(linkHost).filter((host): host is string => host !== null);
  const own = (host: string) => context.ownHosts.some(site => matchesHost(host, site.toLowerCase()));
  const linksOwnSite = hosts.some(own);
  const missingOwnLink = rules.ownLink && !linksOwnSite;
  if (missingOwnLink) {
    checks.push({ code: 'no-own-link', severity: 'blocking',
      message: 'The pitch links none of your pages. Add the page you propose: ' + draft.targetUrl });
  }
  const pageSite = context.prospectHost.toLowerCase().replace(/^www\./, '');
  const elsewhere = hosts.find(host => {
    const ours = own(host);
    const theirs = matchesHost(host, pageSite);
    return !ours && !theirs;
  });
  if (elsewhere) {
    checks.push({ code: 'other-site-link', severity: 'warning',
      message: 'The pitch links ' + elsewhere + ', which is neither your site nor theirs.' });
  }
  return checks;
}

// The whole number only: 40 is not in 2040, 140 or 40.5.
function saysNumber(text: string, value: string) {
  const digits = value.replace('.', '\\.');
  return new RegExp('(?<!\\d[.,]?)' + digits + '(?![.,]?\\d)').test(text);
}

function figureChecks(body: string, context: PitchContext): PitchCheck[] {
  const known = context.profileText + '\n' + (context.pageText ?? '');
  const unsupported = [...body.matchAll(figure)].map(match => match[0]).find(found => {
    const value = number.exec(found)![0];
    return !saysNumber(known, value);
  });
  if (!unsupported) return [];
  return [{ code: 'unsupported-figure', severity: 'warning', message: 'The pitch says "' + unsupported
    + '", which neither your product profile nor the page says. Add it to the profile or take it out.' }];
}

// The footer is what the e-mail says about the sender, so a pitch prepared while the sender was being saved can lack it
// even though a sender is saved now.
function senderChecks(footer: string, sender: OutreachSender | null): PitchCheck[] {
  if (!sender?.name.trim()) {
    return [{ code: 'missing-sender', severity: 'blocking',
      message: 'Say who the pitch is from under Sender before approving it.' }];
  }
  if (!footer.trim()) {
    return [{ code: 'missing-sender', severity: 'blocking',
      message: 'This pitch has no footer yet. Save the sender again under Sender to add it, then approve.' }];
  }
  const checks: PitchCheck[] = [];
  if (!sender.postalAddress?.trim()) {
    checks.push({ code: 'missing-postal-address', severity: 'warning', message: 'The footer has no postal address. '
      + 'Some laws on commercial e-mail, such as in the United States, ask for one. Add it under Sender.' });
  }
  if (!sender.optOut?.trim()) {
    checks.push({ code: 'missing-opt-out', severity: 'warning',
      message: 'The footer does not say how to stop hearing from you. Add an opt-out line under Sender.' });
  }
  return checks;
}

function recipientChecks(to: string | null, region: ConsentRegion | null): PitchCheck[] {
  if (!to) {
    return [{ code: 'no-recipient', severity: 'warning',
      message: 'No address to send to. Copy the pitch and use the site\'s contact page or form.' }];
  }
  const personal = !isRoleAddress(to);
  if (!personal) return [];
  if (region === 'uk') {
    return [{ code: 'consent-region', severity: 'warning', message: 'This looks like one person\'s address on a UK '
      + 'site. UK rules can ask for their consent first when they work for themselves.' }];
  }
  if (region === 'ca') {
    return [{ code: 'consent-region', severity: 'warning', message: 'This looks like one person\'s address on a '
      + 'Canadian site. Canada\'s anti-spam law allows it only when the address is published without a no-e-mail note '
      + 'and the pitch is about their work.' }];
  }
  return [];
}

// Blocking checks hold the approval. Warnings are shown and left to the person.
export function pitchChecks(draft: PitchDraft, context: PitchContext,
  rules: PitchCheckRules = { ownLink: true }): PitchCheck[] {
  const checks: PitchCheck[] = [];
  if (!draft.subject.trim()) {
    checks.push({ code: 'missing-subject', severity: 'blocking', message: 'Write a subject line.' });
  }
  if (!draft.body.trim()) {
    checks.push({ code: 'missing-body', severity: 'blocking', message: 'Write the pitch.' });
  }
  const plainQuotes = draft.body.replace(typographicApostrophes, '\'');
  const offer = paymentOffer.exec(plainQuotes);
  if (offer) {
    checks.push({ code: 'payment-offer', severity: 'blocking',
      message: 'The pitch offers payment ("' + offer[0] + '"). A mention request offers no money.' });
  }
  checks.push(...quoteChecks(draft.body, context.pageText));
  checks.push(...linkChecks(draft, context, rules));
  checks.push(...senderChecks(draft.footer, context.sender));
  checks.push(...recipientChecks(draft.to, context.consentRegion));
  checks.push(...figureChecks(draft.body, context));
  const wordCount = words(draft.body).split(' ').filter(Boolean).length;
  if (wordCount > longPitchWords) {
    checks.push({ code: 'long-pitch', severity: 'warning',
      message: 'The pitch has ' + wordCount + ' words. Keep it under ' + longPitchWords + '.' });
  }
  const blocking = checks.filter(check => check.severity === 'blocking');
  const warnings = checks.filter(check => check.severity === 'warning');
  return [...blocking, ...warnings];
}

export function blockingPitchChecks(checks: PitchCheck[]) {
  return checks.filter(check => check.severity === 'blocking');
}

// An e-mail address may hold "?", "#", "&", "%" or ",", which a mailto address reads as headers or a second recipient.
// Percent-encoding all but "@" (RFC 6068) keeps one recipient and adds no header.
function mailtoRecipient(address: string) {
  return encodeURIComponent(address).replace(/%40/g, '@');
}

// What the person sends: the approved text, and a mail app address when the whole text fits in one.
export function pitchHandoff(draft: PitchDraft): PitchHandoff {
  const text = pitchText(draft);
  let mailto: string | null = null;
  if (draft.to) {
    const address = 'mailto:' + mailtoRecipient(draft.to) + '?subject=' + encodeURIComponent(draft.subject) + '&body='
      + encodeURIComponent(text);
    if (address.length <= mailtoMaxLength) mailto = address;
  }
  return { to: draft.to, subject: draft.subject, text, mailto };
}

// One entry of a batch approval: the pitch, and the content hash of the version the person read.
type BatchEntry = { pitchId: string; contentHash: string } | { pitchId: string | null; reason: string };

export function batchApproval(item: Record<string, unknown>): BatchEntry {
  const { pitchId, contentHash } = item;
  const namesPitch = typeof pitchId === 'string' && isUUID(pitchId);
  if (!namesPitch) return { pitchId: null, reason: 'Give the id of a pitch.' };
  const namesVersion = typeof contentHash === 'string' && /^[a-f0-9]{64}$/.test(contentHash);
  if (!namesVersion) return { pitchId, reason: 'Give the content hash of the version you read.' };
  return { pitchId, contentHash };
}
