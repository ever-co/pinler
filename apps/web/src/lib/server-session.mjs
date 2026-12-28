import { createCipheriv, createDecipheriv, createHash, randomBytes } from 'node:crypto';

export const cookieName = 'pinler_session';
export const lifetimeSeconds = 8 * 60 * 60;

function key() {
  const configured = process.env.PINLER_WEB_SESSION_SECRET;
  if (configured && configured.length >= 32) return createHash('sha256').update(configured).digest();
  if (configured || process.env.NODE_ENV === 'production') {
    throw new Error('Set PINLER_WEB_SESSION_SECRET to a random secret of at least 32 characters.');
  }
  const id = Symbol.for('ever-pinler.web.development-session-key');
  return (globalThis[id] ??= randomBytes(32));
}

export function seal(token, now = Date.now()) {
  const iv = randomBytes(12);
  const cipher = createCipheriv('aes-256-gcm', key(), iv);
  const plaintext = JSON.stringify({ token, expires: now + lifetimeSeconds * 1000 });
  const ciphertext = Buffer.concat([cipher.update(plaintext), cipher.final()]);
  return Buffer.concat([iv, cipher.getAuthTag(), ciphertext]).toString('base64url');
}

export function unseal(cookie, now = Date.now()) {
  if (typeof cookie !== 'string' || !cookie || cookie.length > 4096) return null;
  const secret = key();
  try {
    const raw = Buffer.from(cookie, 'base64url');
    const decipher = createDecipheriv('aes-256-gcm', secret, raw.subarray(0, 12));
    decipher.setAuthTag(raw.subarray(12, 28));
    const value = JSON.parse(Buffer.concat([decipher.update(raw.subarray(28)), decipher.final()]).toString());
    return typeof value.token === 'string' && value.expires > now ? value.token : null;
  } catch {
    return null;
  }
}

export function sameOrigin(request) {
  const origin = request.headers.get('origin');
  if (!origin) return false;
  try {
    return origin === new URL(process.env.PINLER_PUBLIC_URL || request.url).origin;
  } catch {
    return false;
  }
}

const reportQueries = new Map([
  ['answer-cohorts', ['limit', 'offset', 'baselineFrom', 'baselineTo', 'currentFrom', 'currentTo', 'evidenceLimit', 'evidenceOffset']],
  ['audit-history', ['limit', 'offset', 'from', 'to']],
  ['audit-campaign', ['anchorRunId', 'limit', 'offset', 'from', 'to']],
  ['reports', ['limit', 'offset', 'group', 'evidenceLimit', 'evidenceOffset']],
  ['submissions', ['limit', 'offset', 'state']],
  ['destination-recommendations', ['limit', 'offset', 'goal']],
  ['content', ['limit', 'offset', 'state', 'q', 'run', 'url']],
  ['cited-pages', ['days', 'owner', 'limit', 'offset']],
  ['prospects', ['state', 'reason', 'host', 'limit', 'offset']],
  ['pitches', ['state', 'prospectId', 'limit', 'offset']],
  ['press-releases', ['state', 'format', 'limit', 'offset']],
]);
// The destination catalog is shared by every project, so its queries are keyed by the whole path.
const catalogQueries = new Map([
  ['destinations', ['q', 'kind', 'limit', 'offset']],
  ['destinations/lookup', ['id']],
]);

// The query keys passed on to the API for an approved path. Any other key stays in the browser.
export function forwardedQueryKeys(method, segments) {
  if (method === 'DELETE' && segments[2] === 'content') return ['revision'];
  if (method !== 'GET') return [];
  const threadList = segments[2] === 'outreach' && segments.length === 3;
  if (threadList) return ['state', 'prospectId', 'limit', 'offset'];
  const keys = catalogQueries.get(segments.join('/')) ?? reportQueries.get(segments[2]) ?? ['limit', 'offset', 'series', 'days'];
  if (segments[2] === 'saved-views') return [...keys, 'state'];
  return keys;
}

export function approvedPath(method, segments) {
  const path = segments.join('/');
  const id = '[A-Za-z0-9_-]+';
  if (!segments.every((s) => /^[A-Za-z0-9_-]+$/.test(s))) return false;
  if (method === 'GET' && new RegExp('^projects/' + id + '/(alerts|alert-rules|alert-sinks)$').test(path)) return true;
  if (method === 'POST' && new RegExp('^projects/' + id + '/(alert-rules(/' + id + '/state)?|alerts/' + id + '/(read|retry))$').test(path)) return true;
  if (method === 'GET' && (path === 'providers' || path === 'usage' || path === 'writers')) return true;
  if (['GET','POST'].includes(method) && new RegExp('^projects/' + id + '/saved-views$').test(path)) return true;
  if (['GET','PATCH'].includes(method) && new RegExp('^projects/' + id + '/saved-views/' + id + '$').test(path)) return true;
  if (['GET', 'PATCH', 'DELETE'].includes(method) && new RegExp('^providers/' + id + '/settings$').test(path))
    return true;
  if (method === 'GET' && new RegExp('^providers/' + id + '/properties$').test(path)) return true;
  if (method === 'GET' && new RegExp('^projects/' + id + '/audit-history(/' + id + '/compare/' + id + ')?$').test(path)) return true;
  if (method === 'GET' && new RegExp('^projects/' + id + '/audit-campaign$').test(path)) return true;
  const pack = '[a-z][a-z0-9-]{0,63}';
  if (method === 'GET' && new RegExp('^projects/' + id + '/packs(/' + pack + ')?$').test(path)) return true;
  if (method === 'POST' && new RegExp('^projects/' + id + '/packs/' + pack + '/apply$').test(path)) return true;
  if ((method === 'GET' || method === 'POST') && path === 'projects') return true;
  if (method === 'GET' && (path === 'destinations' || path === 'destinations/lookup')) return true;
  if (['GET', 'PUT', 'DELETE'].includes(method) && path === 'github-connection') return true;
  if (['GET', 'POST'].includes(method) && path === 'workspace/invitations') return true;
  if (method === 'GET' && path === 'workspace/members') return true;
  if (['PATCH', 'DELETE'].includes(method) && new RegExp('^workspace/members/' + id + '$').test(path)) return true;
  if (method === 'DELETE' && new RegExp('^workspace/invitations/' + id + '$').test(path)) return true;
  if (method === 'POST' && (path === 'invitations/preview' || path === 'invitations/accept')) return true;
  if (['GET', 'PUT'].includes(method) && new RegExp('^projects/' + id + '/profile$').test(path)) return true;
  if (method === 'POST' && new RegExp('^projects/' + id + '/profile/facts$').test(path)) return true;
  if (method === 'GET' && new RegExp('^projects/' + id + '/destination-recommendations$').test(path)) return true;
  if (method === 'GET' && new RegExp('^projects/' + id + '/destination-candidates(/lists)?$').test(path)) return true;
  if (['GET', 'PUT'].includes(method) && new RegExp('^projects/' + id + '/submission-campaign$').test(path)) return true;
  if (method === 'POST' && new RegExp('^projects/' + id + '/submission-campaign/(targets|approve-all)$').test(path)) return true;
  if (['GET', 'POST'].includes(method) && new RegExp('^projects/' + id + '/submissions$').test(path)) return true;
  if (['GET', 'PATCH'].includes(method) && new RegExp('^projects/' + id + '/submissions/' + id + '$').test(path)) return true;
  if (method === 'POST' && new RegExp('^projects/' + id + '/submissions/' + id + '/(refresh|withdraw|skip|approve|result|check|send|summary-suggestion)$').test(path)) return true;
  if (['GET', 'POST', 'DELETE'].includes(method) && new RegExp('^projects/' + id + '/submissions/(report/share|badge)$').test(path)) return true;
  if (method === 'GET' && new RegExp('^projects/' + id + '/submissions/' + id + '/(handoff|replacements)$').test(path)) return true;
  const content = '^projects/' + id + '/content/';
  if (['GET', 'PUT'].includes(method) && new RegExp(content + 'settings$').test(path)) return true;
  if (['GET', 'POST'].includes(method) && new RegExp(content + 'headlines$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'queue$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'suggestions$').test(path)) return true;
  if (['GET', 'PATCH'].includes(method) && new RegExp(content + 'headlines/' + id + '$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'headlines/' + id + '/(schedule|decline)$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'headlines/' + id + '/brief$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'headlines/' + id + '/(article|write)$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'headlines/' + id + '/writing$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'articles$').test(path)) return true;
  if (['GET', 'PATCH'].includes(method) && new RegExp(content + 'articles/' + id + '$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'articles/' + id + '/versions(/[1-9][0-9]{0,8})?$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'articles/' + id + '/(approve|publish|unpublish|index-check)$').test(path)) return true;
  if (['GET', 'POST'].includes(method) && new RegExp(content + 'webhooks$').test(path)) return true;
  if (['PATCH', 'DELETE'].includes(method) && new RegExp(content + 'webhooks/' + id + '$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'webhooks/' + id + '/deliveries$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'deliveries/' + id + '/retry$').test(path)) return true;
  if (['GET', 'PATCH'].includes(method) && new RegExp(content + 'site$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'site/key-check$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'index-pings$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'index-pings/' + id + '/retry$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'index-checks$').test(path)) return true;
  if (['GET', 'POST'].includes(method) && new RegExp(content + 'link-pages$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'link-pages/refresh$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + '(link-refreshes|updates)$').test(path)) return true;
  if (method === 'PATCH' && new RegExp(content + 'link-pages/' + id + '$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'articles/' + id + '/link-suggestions$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'articles/' + id + '/cover-options$').test(path)) return true;
  if (['PUT', 'DELETE'].includes(method) && new RegExp(content + 'articles/' + id + '/cover$').test(path)) return true;
  if (['PUT', 'DELETE'].includes(method) && new RegExp(content + 'articles/' + id + '/tool$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'articles/' + id + '/tool/write$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'video-(options|lookup)$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'news-options$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'transcript-options$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'sourced-headlines$').test(path)) return true;
  if (['GET', 'POST'].includes(method) && new RegExp(content + 'page-sets$').test(path)) return true;
  if (['GET', 'PATCH', 'DELETE'].includes(method) && new RegExp(content + 'page-sets/' + id + '$').test(path)) return true;
  if (['GET', 'POST'].includes(method) && new RegExp(content + 'page-sets/' + id + '/rows$').test(path)) return true;
  if (method === 'DELETE' && new RegExp(content + 'page-sets/' + id + '/rows/' + id + '$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'page-sets/' + id + '/(preview|pages)$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'export$').test(path)) return true;
  if (['GET', 'PATCH'].includes(method) && new RegExp(content + 'repository$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'repository/check$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'repository-syncs$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'repository-syncs/' + id + '/retry$').test(path)) return true;
  if (['GET', 'POST'].includes(method) && new RegExp(content + 'cms-connections$').test(path)) return true;
  if (['PATCH', 'DELETE'].includes(method) && new RegExp(content + 'cms-connections/' + id + '$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'cms-connections/' + id + '/check$').test(path)) return true;
  if (method === 'GET' && new RegExp(content + 'cms-connections/' + id + '/syncs$').test(path)) return true;
  if (method === 'POST' && new RegExp(content + 'cms-syncs/' + id + '/retry$').test(path)) return true;
  const mentions = '^projects/' + id + '/';
  if (['GET', 'PUT'].includes(method) && new RegExp(mentions + 'buyer-questions$').test(path)) return true;
  if (method === 'POST' && new RegExp(mentions + 'buyer-questions/(suggestions|track)$').test(path)) return true;
  if (method === 'GET' && new RegExp(mentions + 'cited-pages$').test(path)) return true;
  if (method === 'POST' && new RegExp(mentions + 'cited-pages/[0-9a-f]{64}/check$').test(path)) return true;
  const uuid = '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}';
  const prospect = mentions + 'prospects/' + uuid;
  if (method === 'GET' && new RegExp(mentions + 'prospects$').test(path)) return true;
  if (method === 'POST' && new RegExp(mentions + 'prospects/(refresh|import)$').test(path)) return true;
  if (['GET', 'PATCH'].includes(method) && new RegExp(prospect + '$').test(path)) return true;
  if (method === 'POST' && new RegExp(prospect + '/check$').test(path)) return true;
  if (['GET', 'PUT'].includes(method) && new RegExp(mentions + 'outreach/targeting$').test(path)) return true;
  if (['GET', 'POST'].includes(method) && new RegExp(mentions + 'outreach/blocked-domains$').test(path)) return true;
  if (method === 'POST' && new RegExp(mentions + 'outreach/blocked-domains/unblock$').test(path)) return true;
  if (method === 'GET' && new RegExp(prospect + '/contacts$').test(path)) return true;
  if (method === 'POST' && new RegExp(prospect + '/contacts/refresh$').test(path)) return true;
  if (['GET', 'PUT'].includes(method) && new RegExp(mentions + 'outreach/sender$').test(path)) return true;
  const pitch = mentions + 'pitches/' + uuid;
  if (['GET', 'POST'].includes(method) && new RegExp(mentions + 'pitches$').test(path)) return true;
  if (['GET', 'PATCH'].includes(method) && new RegExp(pitch + '$').test(path)) return true;
  if (method === 'POST' && new RegExp(pitch + '/(draft|write|approve|sent|skip)$').test(path)) return true;
  if (method === 'POST' && new RegExp(mentions + 'pitches/approve$').test(path)) return true;
  if (method === 'GET' && new RegExp(pitch + '/handoff$').test(path)) return true;
  const press = mentions + 'press-releases/' + uuid;
  if (['GET', 'POST'].includes(method) && new RegExp(mentions + 'press-releases$').test(path)) return true;
  if (['GET', 'PATCH'].includes(method) && new RegExp(press + '$').test(path)) return true;
  if (method === 'POST' && new RegExp(press + '/(approve|archive|restore)$').test(path)) return true;
  if (method === 'GET' && new RegExp(press + '/export$').test(path)) return true;
  const thread = mentions + 'outreach/' + uuid;
  if (method === 'GET' && new RegExp(mentions + 'outreach$').test(path)) return true;
  if (method === 'GET' && new RegExp(mentions + 'outreach/report$').test(path)) return true;
  if (['GET', 'PUT'].includes(method) && new RegExp(mentions + 'outreach/follow-up-settings$').test(path)) return true;
  if (['GET', 'PATCH'].includes(method) && new RegExp(thread + '$').test(path)) return true;
  if (method === 'POST' && new RegExp(thread + '/(replies|follow-up|reply-draft|redirect|check)$').test(path)) return true;
  if (method === 'DELETE' && new RegExp(thread + '/replies/' + uuid + '$').test(path)) return true;
  if (method === 'GET' || method === 'POST') {
    if (new RegExp('^projects/' + id + '/(runs|briefs|schedules|watchlist|estimates)$').test(path)) return true;
  }
  if (method === 'GET' && new RegExp('^projects/' + id + '/runs/' + id + '(/compare/' + id + ')?$').test(path))
    return true;
  if ((method === 'GET' || method === 'POST') &&
      new RegExp('^projects/' + id + '/runs/' + id + '/observations/(0|[1-9][0-9]*)/rank-watch$').test(path))
    return true;
  if (method === 'GET' && new RegExp('^projects/' + id + '/reports(/' + id + ')?$').test(path)) return true;
  if (['GET', 'POST'].includes(method) && new RegExp('^projects/' + id + '/(agency-reports|agency-approvals)$').test(path)) return true;
  if (method === 'POST' && new RegExp('^projects/' + id + '/agency-invitations/preview$').test(path)) return true;
  if (method === 'DELETE' && new RegExp('^projects/' + id + '/agency-approvals/' + id + '$').test(path)) return true;
  if (method === 'GET' && new RegExp('^projects/' + id + '/agency-reports/' + id + '/(sources|summary)$').test(path)) return true;
  if (['POST', 'DELETE'].includes(method) && new RegExp('^projects/' + id + '/agency-reports/' + id + '/(invitation|share)$').test(path)) return true;
  if (method === 'GET' && new RegExp('^projects/' + id + '/(dashboard|actions|answer-cohorts)$').test(path)) return true;
  if (method === 'GET' && new RegExp('^projects/' + id + '/ownership$').test(path)) return true;
  if (method === 'POST' && new RegExp('^projects/' + id + '/ownership/check$').test(path)) return true;
  if (method === 'POST' && new RegExp('^projects/' + id + '/watchlist/' + id + '/(runs|schedules)$').test(path))
    return true;
  return method === 'PATCH' && new RegExp('^projects/' + id + '/(actions|schedules)/' + id + '$').test(path);
}

// Cookies are marked Secure in production and whenever the public address uses HTTPS.
export function secureCookie(requestUrl) {
  if (process.env.NODE_ENV === 'production') return true;
  return new URL(process.env.PINLER_PUBLIC_URL || requestUrl).protocol === 'https:';
}
