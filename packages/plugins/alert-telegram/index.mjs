import { setTimeout as wait } from 'node:timers/promises';

// The worker allows ten seconds per delivery, so only a short wait fits before trying again.
const shortWaitSeconds = 3;
const uuid = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;
const instant = /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?Z$/;
const triggerName = /^[a-z][a-z0-9-]{0,63}$/;
const botToken = /^\d+:[\w-]+$/;
const chatId = /^(?:-?\d+|@\w+)$/;
const errorCode = /^[A-Z][A-Z0-9_]{1,40}$/;

function setting(name, pattern) {
  const value = process.env[name]?.trim();
  if (!value || !pattern.test(value)) throw new Error('Set ' + name + ' to send research alerts to Telegram.');
  return value;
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

const token = setting('PINLER_ALERT_TELEGRAM_BOT_TOKEN', botToken);
const chat = setting('PINLER_ALERT_TELEGRAM_CHAT_ID', chatId);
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

// A trigger added to the API after this sink still reaches the chat, under a general headline.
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
  const lines = [headline(event) + '.', 'Observed ' + date + '.'];
  if (!origin) {
    lines.push('Project ' + event.projectId + ', run ' + event.runId + '.');
    return lines.join('\n');
  }
  const project = origin + '/projects/' + event.projectId;
  const panel = panels.get(event.trigger);
  if (panel) lines.push(panel.label + ': ' + project + panel.path);
  const runs = project + '/runs/';
  lines.push('Open the run: ' + runs + event.runId);
  if (event.baselineRunId) lines.push('Previous run: ' + runs + event.baselineRunId);
  return lines.join('\n');
}

function failureCode(error) {
  const code = error?.cause?.code ?? error?.code;
  if (typeof code !== 'string' || !errorCode.test(code)) return '';
  return ' (' + code + ')';
}

function refusalReason(reply) {
  const description = reply?.description;
  if (typeof description !== 'string') return '';
  const redacted = description.split(token).join('[redacted]');
  return ': ' + redacted.replace(/[\x00-\x1f\x7f]/g, ' ').slice(0, 200);
}

async function readReply(response) {
  try {
    return await response.json();
  } catch {
    return undefined;
  }
}

async function post(body, signal) {
  let response;
  try {
    response = await fetch('https://api.telegram.org/bot' + token + '/sendMessage', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body,
      signal,
    });
  } catch (error) {
    signal.throwIfAborted();
    throw new Error('Telegram could not be reached' + failureCode(error) + '.');
  }
  const reply = await readReply(response);
  signal.throwIfAborted();
  return { status: response.status, ok: response.ok, reply };
}

// Telegram's flood control names the seconds to wait in parameters.retry_after.
function retryAfterSeconds(result) {
  const seconds = result.reply?.parameters?.retry_after;
  if (!Number.isInteger(seconds) || seconds < 0) return undefined;
  return seconds;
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
  return new Error('Telegram rate limited the research alert' + hint + '.');
}

export default {
  version: 1,
  capability: 'receive-research-alert',
  id: 'telegram',
  name: 'Telegram chat',
  async deliver(event, { signal }) {
    const text = messageText(event);
    signal.throwIfAborted();
    // Plain text: Telegram reads no markup when parse_mode is absent, so nothing in the message is interpreted.
    const body = JSON.stringify({ chat_id: chat, text, link_preview_options: { is_disabled: true } });
    let result = await post(body, signal);
    const firstWait = retryAfterSeconds(result);
    const retry = result.status === 429 && isShortWait(firstWait);
    if (retry) {
      await pause(firstWait, signal);
      result = await post(body, signal);
    }
    if (result.ok && result.reply?.ok === true) return;
    if (result.status === 429) throw rateLimited(retryAfterSeconds(result));
    throw new Error('Telegram refused the research alert with HTTP ' + result.status + refusalReason(result.reply) + '.');
  },
};
