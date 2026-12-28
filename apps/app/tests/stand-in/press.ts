// SPDX-License-Identifier: Apache-2.0
// The press releases of the stand-in: kept per project, checked and written out as the server does in short. Every
// name and address is made up.
import type { PressPickup, PressQuote, PressRelease, PressReleaseCheck, PressReleaseUpdateInput } from '@ever-pinler/runtime-api-client/api';
import { answerDistribution } from './press-distribution.ts';

type Answer = { status: number; value: unknown };
type State = PressRelease['state'];

const states: readonly State[] = ['draft', 'approved', 'archived'];
const months = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

const refusal = (status: number, code: string, message: string): Answer => ({ status, value: { status, code, message } });
const ok = (value: unknown): Answer => ({ status: 200, value });

const blocking = (code: string, message: string): PressReleaseCheck => ({ code, severity: 'blocking', message });

function checksOf(release: PressRelease): PressReleaseCheck[] {
  const checks: PressReleaseCheck[] = [];
  if (!release.headline.trim()) checks.push(blocking('missing-headline', 'Write a headline.'));
  const missing = [release.city.trim() ? '' : 'the city', release.releaseDate ? '' : 'the release date'].filter(Boolean);
  if (missing.length) checks.push(blocking('missing-dateline', `Add ${missing.join(' and ')}. A release opens with both.`));
  const words = release.body.split(/\s+/).filter(Boolean).length;
  if (!words) checks.push(blocking('missing-body', 'Write the announcement.'));
  for (const quote of release.quotes) {
    if (!(quote.speaker ?? '').trim() || !(quote.role ?? '').trim()) {
      checks.push(blocking('quote-without-speaker', `Say who said "${quote.text}", with their name and role.`));
    } else if (!quote.confirmed) {
      checks.push(blocking('quote-not-confirmed', `Confirm that ${quote.speaker} agreed to be quoted with these words.`));
    }
  }
  if (!release.about.trim()) {
    checks.push(blocking('missing-about', 'Add the paragraph about your product or company that closes the release.'));
  }
  if (!release.contactName.trim() || !release.contactEmail) {
    checks.push(blocking('missing-contact', 'Add a press contact with a name and an e-mail address.'));
  }
  if (words && (words < 200 || words > 800)) {
    checks.push({ code: 'body-length', severity: 'warning', message: `The text has ${words} words. Most outlets expect 200 to 800.` });
  }
  return checks;
}

function contentHashOf(release: PressRelease) {
  const { kind, headline, subheading, city, releaseDate, body, quotes, evidence, about, contactName, contactEmail } = release;
  const fields = JSON.stringify([kind, headline, subheading, city, releaseDate, body, quotes, evidence, about, contactName, contactEmail]);
  let hash = 0;
  for (const letter of fields) hash = (hash * 31 + letter.charCodeAt(0)) >>> 0;
  return `hash-${hash.toString(16)}`;
}

function checked(release: PressRelease, at: string): PressRelease {
  release.checks = checksOf(release);
  release.contentHash = contentHashOf(release);
  release.updatedAt = at;
  return release;
}

function longDate(day: string | null) {
  const [year, month, date] = (day ?? '').split('-').map(Number);
  if (!year || !month || !date) return '';
  return `${months[month - 1]} ${date}, ${year}`;
}

const said = (quote: PressQuote) => `"${quote.text.trim()}" (${[(quote.speaker ?? '').trim(), (quote.role ?? '').trim()].filter(Boolean).join(', ')})`;

function blocksOf(release: PressRelease) {
  const [opening = '', ...rest] = release.body.trim().split(/\n\s*\n/).map((paragraph) => paragraph.trim());
  const dateline = [release.city.trim().toUpperCase(), longDate(release.releaseDate)].filter(Boolean).join(', ');
  const lead = [dateline, opening].filter(Boolean).join(': ');
  const contact = [release.contactName.trim(), release.contactEmail ?? ''].filter(Boolean).join(', ');
  const paragraphs = [lead, ...rest, ...release.quotes.map(said)].filter(Boolean);
  return { paragraphs, contact };
}

const escaped = (words: string) => words.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');

function written(release: PressRelease, format: string) {
  const { paragraphs, contact } = blocksOf(release);
  const subheading = release.subheading?.trim() ?? '';
  if (format === 'markdown') {
    const blocks = [`# ${release.headline}`, subheading && `## ${subheading}`, ...paragraphs];
    if (release.about) blocks.push(`## About\n\n${release.about}`);
    if (contact) blocks.push(`## Press contact\n\n${contact}`);
    return `${blocks.filter(Boolean).join('\n\n')}\n`;
  }
  if (format === 'html') {
    const blocks = [`<h1>${escaped(release.headline)}</h1>`, subheading && `<h2>${escaped(subheading)}</h2>`];
    blocks.push(...paragraphs.map((paragraph) => `<p>${escaped(paragraph)}</p>`));
    if (release.about) blocks.push(`<h2>About</h2>\n<p>${escaped(release.about)}</p>`);
    if (contact) blocks.push(`<h2>Press contact</h2>\n<p>${escaped(contact)}</p>`);
    return `${blocks.filter(Boolean).join('\n')}\n`;
  }
  const blocks = [release.headline, subheading, ...paragraphs];
  if (release.about) blocks.push(`About\n${release.about}`);
  if (contact) blocks.push(`Press contact\n${contact}`);
  return `${blocks.filter(Boolean).join('\n\n')}\n`;
}

let clock = 0;

/** A moment after the last one, so the newest change comes first in the list. */
function now() {
  clock += 1;
  return new Date(Date.parse('2026-12-20T09:00:00Z') + clock * 60_000).toISOString();
}

function started(id: string, kind: PressRelease['kind'], about: string): PressRelease {
  const at = now();
  const release: PressRelease = {
    id,
    state: 'draft',
    kind,
    headline: '',
    subheading: null,
    city: '',
    releaseDate: null,
    body: '',
    quotes: [],
    evidence: [],
    about,
    contactName: '',
    contactEmail: null,
    checks: [],
    contentHash: '',
    approved: false,
    approvedAt: null,
    revision: 1,
    createdAt: at,
    updatedAt: at,
  };
  return checked(release, at);
}

function listOf(releases: readonly PressRelease[], url: URL) {
  const state = url.searchParams.get('state') ?? 'draft';
  const limit = Number(url.searchParams.get('limit') ?? 20);
  const offset = Number(url.searchParams.get('offset') ?? 0);
  const inState = releases.filter((release) => release.state === state).sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
  const counts = Object.fromEntries(states.map((one) => [one, releases.filter((release) => release.state === one).length]));
  return { releases: inState.slice(offset, offset + limit), total: inState.length, counts, limit, offset };
}

function updated(release: PressRelease, input: PressReleaseUpdateInput): Answer {
  if (release.state === 'archived') return refusal(409, 'conflict', 'This release is archived. Restore it before changing it.');
  if (input.revision !== release.revision) return refusal(409, 'conflict', 'The release changed while it was saved. Read it again.');
  const { revision: _revision, ...change } = input;
  Object.assign(release, change);
  release.revision += 1;
  release.approved = false;
  release.approvedAt = null;
  release.state = 'draft';
  return ok(checked(release, now()));
}

function approved(release: PressRelease, contentHash: unknown): Answer {
  if (contentHash !== release.contentHash) return refusal(409, 'conflict', 'The release changed since you read it. Read it again.');
  const holding = release.checks.find((check) => check.severity === 'blocking');
  if (holding) return refusal(400, 'invalid_input', holding.message);
  release.approved = true;
  release.approvedAt = now();
  release.state = 'approved';
  release.updatedAt = release.approvedAt;
  return ok(release);
}

function changed(release: PressRelease, method: string, part: string, body: Record<string, unknown>): Answer {
  if (method === 'PATCH' && part === '') return updated(release, body as unknown as PressReleaseUpdateInput);
  if (method === 'POST' && part === 'approve') return approved(release, body.contentHash);
  if (method === 'POST' && part === 'archive') {
    release.state = 'archived';
    release.updatedAt = now();
    return ok(release);
  }
  if (method === 'POST' && part === 'restore') {
    release.state = release.approved ? 'approved' : 'draft';
    release.updatedAt = now();
    return ok(release);
  }
  return refusal(404, 'not_found', 'Unknown operation.');
}

/** `rest` is what follows `/press-releases` in the address. */
export function answerPress(
  releases: PressRelease[],
  made: () => string,
  about: string,
  method: string,
  rest: string,
  url: URL,
  body: unknown,
  pickupsOf: (release: string) => PressPickup[],
): Answer {
  const [id = '', part = '', more = ''] = rest.split('/').filter(Boolean);
  const input = (body ?? {}) as Record<string, unknown>;
  if (!id && method === 'POST') {
    const release = started(made(), (input.kind as PressRelease['kind']) ?? 'other', about);
    releases.push(release);
    return { status: 201, value: release };
  }
  if (!id) return ok(listOf(releases, url));
  const release = releases.find((one) => one.id === decodeURIComponent(id));
  if (!release) return refusal(404, 'not_found', 'This release does not exist in the project.');
  if (part === 'distribution' || part === 'pickups') return answerDistribution(pickupsOf(release.id), made, method, part, more, body);
  if (method === 'GET' && part === 'export') {
    const format = url.searchParams.get('format') ?? 'markdown';
    return ok({ format, approved: release.approved, contentHash: release.contentHash, content: written(release, format) });
  }
  if (method === 'GET') return ok(release);
  return changed(release, method, part, input);
}
