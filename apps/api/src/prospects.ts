export const prospectReasons = ['cited', 'leaves-you-out', 'link-gap', 'ranking-list', 'imported'] as const;
export type ProspectReasonKind = (typeof prospectReasons)[number];
// "Leaves you out" follows the reading of a page found for another reason and never stands alone, so the targeting
// cannot leave it out.
export const targetingReasons = prospectReasons.filter(kind => kind !== 'leaves-you-out');
export const prospectStates = ['open', 'shortlisted', 'skipped'] as const;
export type ProspectState = (typeof prospectStates)[number];

export const prospectLimits = { imports: 200, note: 300, skipReason: 300, languages: 20, blockedDomains: 500 };
export const readingFreshDays = 30;

export interface ProspectReason {
  kind: ProspectReasonKind;
  detail: string;
  runId: string | null;
  observation: number | null;
  // What a ranking or a link gap is about: the keyword searched, or the competitor linked. Absent on other reasons.
  subject?: string | null;
}

export interface ProspectReading {
  state: 'found' | 'gone' | 'unreadable';
  linksProduct: boolean;
  mentionsProduct: boolean;
  competitorsLinked: string[];
  competitorsMentioned: string[];
  language: string | null;
  checkedAt: string;
}

const hostPattern = /^(?=.{1,253}$)[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)+$/;
const trackingParameter = /^(utm_[a-z_]+|gclid|fbclid|msclkid|mc_cid|mc_eid)$/i;
const schemePattern = /^[a-z][a-z0-9+.-]*:\/\//i;
const listTitle = /\b(best|top\s+\d+|\d+\s+best|alternatives?|vs\.?|versus|compared|comparisons?|reviews?)\b/i;
const languageAttribute = /<html\b[^>]*?\blang\s*=\s*["']?([a-z]{2,3})(?:[-_][a-z0-9]+)*["'\s>]/i;

export function bareHost(host: string) {
  return host.toLowerCase().replace(/^www\./, '').replace(/\.$/, '');
}

export function siteAddress(host: string) {
  return 'https://' + host + '/';
}

// One address per page: no fragment, no sign-in part, no campaign parameters, and no trailing slash on a path, so the
// same page reached from two answers or two runs is one prospect. Pages are read over https only, so an http address
// stands for its https one.
export function prospectAddress(raw: string) {
  let url: URL;
  try {
    url = new URL(raw.trim());
  } catch {
    return null;
  }
  const web = url.protocol === 'https:' || url.protocol === 'http:';
  if (!web) return null;
  const host = bareHost(url.hostname);
  if (!hostPattern.test(host)) return null;
  url.protocol = 'https:';
  url.hash = '';
  url.username = '';
  url.password = '';
  const tracking = [...url.searchParams.keys()].filter(key => trackingParameter.test(key));
  for (const key of tracking) url.searchParams.delete(key);
  let address = url.toString();
  const pathSlash = url.pathname.length > 1 && url.pathname.endsWith('/') && !url.search;
  if (pathSlash) address = address.slice(0, -1);
  return { address, host };
}

// A pasted line is a page address, or a bare site such as "example.com", which stands for the whole site.
export function importedAddress(line: string) {
  const text = line.trim();
  if (!text) return null;
  if (schemePattern.test(text)) return prospectAddress(text);
  const bare = bareHost(text.replace(/\/+$/, ''));
  if (hostPattern.test(bare)) return { address: siteAddress(bare), host: bare };
  return prospectAddress('https://' + text);
}

export function isSiteAddress(address: string) {
  try {
    const url = new URL(address);
    return url.pathname === '/' && !url.search;
  } catch {
    return false;
  }
}

// A page title that reads as a ranking, a comparison or a list of alternatives, where one more product fits.
export function readsAsList(title: string | null | undefined) {
  if (!title) return false;
  return listTitle.test(title);
}

const titleElement = /<title\b[^>]*>([\s\S]*?)<\/title\s*>/i;
const commonEntities: Record<string, string> = { '&amp;': '&', '&lt;': '<', '&gt;': '>', '&quot;': '"', '&#39;': "'",
  '&apos;': "'", '&nbsp;': ' ' };

export function pageTitle(html: string) {
  const match = titleElement.exec(html);
  if (!match) return null;
  const decoded = match[1]!.replace(/&(amp|lt|gt|quot|#39|apos|nbsp);/g, entity => commonEntities[entity] ?? entity);
  const title = decoded.replace(/\s+/g, ' ').trim();
  if (!title) return null;
  return title.slice(0, 300);
}

export function pageLanguage(html: string) {
  const match = languageAttribute.exec(html);
  if (!match) return null;
  return match[1]!.toLowerCase();
}

function reasonKey(reason: ProspectReason) {
  if (reason.runId) return reason.kind + ' ' + reason.runId + ' ' + String(reason.observation);
  return reason.kind + ' ' + reason.detail;
}

// A page has one standing for this reason at a time, so a newer one replaces the older in place.
const currentOnly: ProspectReasonKind[] = ['cited'];

// Reasons stored before they carried a subject name it in their detail: the keyword in quotes, or the competitor after
// "Links to".
function namesSubject(detail: string, kind: ProspectReasonKind, subject: string) {
  if (kind === 'ranking-list') return detail.includes('"' + subject + '"');
  const linked = 'Links to ' + subject;
  return detail.startsWith(linked + ' (') || detail.startsWith(linked + ',');
}

// One standing per page for being cited, and one per keyword for a ranking or per competitor for a link gap.
function sameStanding(kept: ProspectReason, incoming: ProspectReason) {
  if (kept.kind !== incoming.kind) return false;
  if (currentOnly.includes(incoming.kind)) return true;
  if (incoming.subject === undefined) return false;
  if (kept.subject !== undefined) return kept.subject === incoming.subject;
  if (incoming.subject === null) return false;
  return namesSubject(kept.detail, incoming.kind, incoming.subject);
}

// The first reason of the same standing takes the place of the new one, and the others of that standing go.
function replaceStanding(reasons: ProspectReason[], reason: ProspectReason) {
  const index = reasons.findIndex(item => sameStanding(item, reason));
  if (index < 0) return null;
  const kept = reasons.filter((item, position) => position <= index || !sameStanding(item, reason));
  kept[index] = reason;
  return kept;
}

// Reasons already kept stay in their order. A reason from the same run and observation is not added twice, and a newer
// reason replaces the one kept for the same standing.
export function mergeReasons(kept: ProspectReason[], incoming: ProspectReason[]) {
  let merged = [...kept];
  const keys = new Set(kept.map(reasonKey));
  for (const reason of incoming) {
    const replaced = replaceStanding(merged, reason);
    if (replaced) {
      merged = replaced;
      continue;
    }
    const key = reasonKey(reason);
    if (keys.has(key)) continue;
    keys.add(key);
    merged.push(reason);
  }
  return merged;
}

// A refresh meets the newest runs first, so a reason from an older run only adds a standing not held yet.
export function addOlderReasons(kept: ProspectReason[], older: ProspectReason[]) {
  let merged = kept;
  for (const reason of older) {
    const held = merged.some(item => sameStanding(item, reason));
    if (held) continue;
    merged = mergeReasons(merged, [reason]);
  }
  return merged;
}

// A live page that names or links saved competitors, and neither names nor links the product.
export function leavesYouOut(reading: ProspectReading | null) {
  if (!reading || reading.state !== 'found') return null;
  if (reading.linksProduct || reading.mentionsProduct) return null;
  const named = [...new Set([...reading.competitorsLinked, ...reading.competitorsMentioned])];
  if (!named.length) return null;
  return 'Names ' + named.join(', ') + ', not your product';
}

// The "leaves you out" reason always follows the newest reading, so a page that names the product since is not kept
// for it.
export function readingReasons(reasons: ProspectReason[], reading: ProspectReading | null) {
  const kept = reasons.filter(reason => reason.kind !== 'leaves-you-out');
  const detail = leavesYouOut(reading);
  if (!detail) return kept;
  const reason: ProspectReason = { kind: 'leaves-you-out', detail, runId: null, observation: null };
  return [...kept, reason];
}

// A targeting saved while it still accepted "leaves you out" keeps working: that reason is ignored.
export function targetingSkipReasons(saved: string[]) {
  return saved.filter(kind => targetingReasons.some(reason => reason === kind));
}

export function targetedReasons(reasons: ProspectReason[], skipped: string[]) {
  return reasons.filter(reason => !skipped.includes(reason.kind));
}

// "Leaves you out" only follows the reading of a page found for another reason, so it never keeps a prospect the
// targeting leaves out for every other reason.
export function leftOutByTargeting(reasons: ProspectReason[], skipped: string[]) {
  const found = reasons.filter(reason => reason.kind !== 'leaves-you-out');
  return !targetedReasons(found, skipped).length;
}

export function hostMatches(host: string, site: string) {
  return host === site || host.endsWith('.' + site);
}

export function blockedBy(host: string, blocked: string[]) {
  return blocked.find(site => hostMatches(host, site)) ?? null;
}

function ageInDays(checkedAt: string, now: Date) {
  return (now.getTime() - new Date(checkedAt).getTime()) / 86_400_000;
}

// A page is shortlisted only from a recent reading that found it live, in a targeted language, without a link to the
// product already: anything else would be a pitch about a page that is gone or already done. When the targeting names
// languages, a page whose language is unknown is not known to be in one of them.
export function shortlistProblem(reading: ProspectReading | null, languages: string[], now = new Date()) {
  if (!reading) return 'Read the page first, so Pinler knows it is live and does not link you yet.';
  if (ageInDays(reading.checkedAt, now) > readingFreshDays) {
    return 'Read the page again: the last reading is more than 30 days old.';
  }
  if (reading.state === 'gone') return 'The page is gone, so there is nothing to ask about. Skip it instead.';
  if (reading.state === 'unreadable') {
    return 'Pinler could not read the page. Open it yourself, then read it again or skip it.';
  }
  if (reading.linksProduct) return 'The page already links to your product. Skip it instead.';
  if (!languages.length) return null;
  if (reading.language === null) {
    return "Pinler does not know this page's language. Read the page; if it still names none, your targeting cannot "
      + 'keep it.';
  }
  if (languages.includes(reading.language)) return null;
  return 'The page is in ' + reading.language + ', a language your targeting leaves out.';
}
