import { setTimeout as wait } from 'node:timers/promises';

// The worker allows ten seconds per delivery, so only a short wait fits before trying again.
const shortWaitSeconds = 3;
const uuid = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;
const instant = /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?Z$/;
const triggerName = /^[a-z][a-z0-9-]{0,63}$/;
const slackError = /^[a-z_]{1,64}$/;
const errorCode = /^[A-Z][A-Z0-9_]{1,40}$/;

function webhookUrl() {
  const url = URL.parse(process.env.PINLER_ALERT_SLACK_WEBHOOK_URL?.trim() ?? '');
  const credentials = Boolean(url?.username || url?.password);
  if (url?.protocol !== 'https:' || credentials)
    throw new Error('Set PINLER_ALERT_SLACK_WEBHOOK_URL to the HTTPS address of a Slack incoming webhook.');
  return url.href;
}

function workspaceOrigin() {
  const value = process.env.PINLER_PUBLIC_URL || process.env.PINLER_AUTH_URL;
  if (!value) return undefined;
  const url = URL.parse(value);
  const web = url?.protocol === 'https:' || url?.protocol === 'http:';
  const credentials = Boolean(url?.username || url?.password);
  if (!web || credentials) throw new Error('Set PINLER_PUBLIC_URL to the origin of the web workspace.');
  return url.origin;
}

const webhook = webhookUrl();
const origin = workspaceOrigin();

function malformed() {
  return new Error('The research alert event is malformed.');
}

function isUuid(value) {
  return typeof value === 'string' && uuid.test(value);
}

function isPosition(value) {
  return Number.isSafeInteger(value) && value > 0;
}

function checkEvent(event) {
  const identified = [event.id, event.projectId, event.runId].every(isUuid);
  const baseline = event.baselineRunId === null || isUuid(event.baselineRunId);
  const dated = typeof event.observedAt === 'string' && instant.test(event.observedAt);
  if (event.version !== 1 || !identified || !baseline || !dated) throw malformed();
}

// A trigger added to the API after this sink still reaches the channel, under a general headline.
function otherHeadline(trigger) {
  if (typeof trigger !== 'string' || !triggerName.test(trigger)) throw malformed();
  return 'A new alert is in the project inbox';
}

function headline(event) {
  if (event.trigger === 'run-failed') return 'A research check failed';
  if (event.trigger === 'listing-removed') return 'A destination no longer lists your product';
  if (event.trigger === 'outreach-needs-you') return 'A reply needs you';
  if (event.trigger === 'pitch-drafted') return 'A draft is ready to read';
  if (event.trigger === 'mention-live') return 'A page now mentions your product';
  if (event.trigger === 'mention-removed') return 'A page no longer mentions your product';
  if (event.trigger === 'submissions-weekly') return 'Submissions changed this week';
  if (event.trigger !== 'rank-changed') return otherHeadline(event.trigger);
  const measured = isPosition(event.previousPosition) && isPosition(event.currentPosition);
  if (!measured) throw malformed();
  let direction = 'down';
  if (event.currentPosition < event.previousPosition) direction = 'up';
  return 'Organic rank moved ' + direction + ' from ' + event.previousPosition + ' to ' + event.currentPosition;
}

// Slack reads &, < and > as control characters in message text, links included.
function escape(text) {
  return text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
}

function link(url, label) {
  return '<' + escape(url) + '|' + escape(label) + '>';
}

// Alerts Pinler raises itself also link to the panel where the person acts on them, as the project inbox does.
const panels = new Map([
  ['listing-removed', { label: 'Open Submissions', path: '/submissions' }],
  ['outreach-needs-you', { label: 'Open Mentions', path: '/mentions' }],
  ['pitch-drafted', { label: 'Open Mentions', path: '/mentions' }],
  ['mention-live', { label: 'Open Mentions', path: '/mentions' }],
  ['mention-removed', { label: 'Open Mentions', path: '/mentions' }],
  ['submissions-weekly', { label: 'Open Submissions', path: '/submissions' }],
]);

function messageText(event) {
  checkEvent(event);
  const date = event.observedAt.slice(0, 10) + ' at ' + event.observedAt.slice(11, 16) + ' UTC';
  const lines = ['*' + escape(headline(event)) + '*', escape('Observed ' + date + '.')];
  if (!origin) {
    lines.push(escape('Project ' + event.projectId + ', run ' + event.runId + '.'));
    return lines.join('\n');
  }
  const project = origin + '/projects/' + event.projectId;
  const panel = panels.get(event.trigger);
  if (panel) lines.push(link(project + panel.path, panel.label));
  const runs = project + '/runs/';
  lines.push(link(runs + event.runId, 'Open the run'));
  if (event.baselineRunId) lines.push(link(runs + event.baselineRunId, 'Previous run'));
  return lines.join('\n');
}

function failureCode(error) {
  const code = error?.cause?.code ?? error?.code;
  if (typeof code !== 'string' || !errorCode.test(code)) return '';
  return ' (' + code + ')';
}

async function refusalReason(response) {
  let reply = '';
  try {
    reply = (await response.text()).trim();
  } catch {
    return '';
  }
  if (!slackError.test(reply)) return '';
  return ': ' + reply;
}

async function post(body, signal) {
  let response;
  try {
    response = await fetch(webhook, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body,
      signal,
    });
  } catch (error) {
    signal.throwIfAborted();
    throw new Error('Slack could not be reached' + failureCode(error) + '.');
  }
  const reason = await refusalReason(response);
  signal.throwIfAborted();
  return { status: response.status, ok: response.ok, retryAfter: response.headers.get('retry-after'), reason };
}

// Slack names the seconds to wait in the Retry-After header of a 429 answer.
function retryAfterSeconds(result) {
  const header = result.retryAfter?.trim() ?? '';
  if (!/^\d{1,6}$/.test(header)) return undefined;
  return Number(header);
}

function isShortWait(seconds) {
  return seconds !== undefined && seconds <= shortWaitSeconds;
}

async function pause(seconds, signal) {
  try {
    await wait(seconds * 1000, undefined, { signal });
  } catch {
    signal.throwIfAborted();
  }
}

function rateLimited(seconds) {
  let hint = '';
  if (seconds !== undefined) hint = ', retry after ' + seconds + ' seconds';
  return new Error('Slack rate limited the research alert' + hint + '.');
}

export default {
  version: 1,
  capability: 'receive-research-alert',
  id: 'slack',
  name: 'Slack channel',
  async deliver(event, { signal }) {
    const text = messageText(event);
    signal.throwIfAborted();
    const body = JSON.stringify({ text });
    let result = await post(body, signal);
    const firstWait = retryAfterSeconds(result);
    const retry = result.status === 429 && isShortWait(firstWait);
    if (retry) {
      await pause(firstWait, signal);
      result = await post(body, signal);
    }
    if (result.ok) return;
    if (result.status === 429) throw rateLimited(retryAfterSeconds(result));
    throw new Error('Slack refused the research alert with HTTP ' + result.status + result.reason + '.');
  },
};
