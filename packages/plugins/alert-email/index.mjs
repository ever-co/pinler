import nodemailer from 'nodemailer';

const uuid = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;
const instant = /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?Z$/;
const triggerName = /^[a-z][a-z0-9-]{0,63}$/;
const transportUrl = /^(?:smtps?|direct):/i;
const mailbox = /^[^\s@<>()[\]\\,;:"]+@[^\s@<>()[\]\\,;:"]+$/;
const errorCode = /^E[A-Z]{2,20}$/;

function setting(name) {
  return process.env[name]?.trim() ?? '';
}

// The sign-in sender is only a fallback: setting it on the API also turns on email sign-in.
function mailSender() {
  let sender = { url: setting('PINLER_ALERT_EMAIL_SMTP_URL'), from: setting('PINLER_ALERT_EMAIL_FROM') };
  const ownSender = Boolean(sender.url || sender.from);
  if (!ownSender) sender = { url: setting('PINLER_AUTH_SMTP_URL'), from: setting('PINLER_AUTH_EMAIL_FROM') };
  const usable = transportUrl.test(sender.url);
  if (!usable || !sender.from)
    throw new Error(
      'Set PINLER_ALERT_EMAIL_SMTP_URL and PINLER_ALERT_EMAIL_FROM, or the sign-in mail settings, to email research alerts.',
    );
  return sender;
}

function recipientList() {
  const addresses = (process.env.PINLER_ALERT_EMAIL_TO ?? '')
    .split(',')
    .map((address) => address.trim())
    .filter(Boolean);
  if (!addresses.length || !addresses.every((address) => mailbox.test(address)))
    throw new Error('Set PINLER_ALERT_EMAIL_TO to one or more comma-separated email addresses.');
  return addresses.map((address) => ({ name: '', address }));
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

const sender = mailSender();
const recipients = recipientList();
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

// A trigger added to the API after this sink still reaches the recipients, under a general headline.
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

function messageBody(event) {
  const date = event.observedAt.slice(0, 10) + ' at ' + event.observedAt.slice(11, 16) + ' UTC';
  const lines = [headline(event) + '.', 'Observed ' + date + '.', ''];
  if (!origin) {
    lines.push('Project ' + event.projectId + ', run ' + event.runId + '.');
  } else {
    const project = origin + '/projects/' + event.projectId;
    const panel = panels.get(event.trigger);
    if (panel) lines.push(panel.label + ': ' + project + panel.path);
    const runs = project + '/runs/';
    lines.push('Open the run: ' + runs + event.runId);
    if (event.baselineRunId) lines.push('Previous run: ' + runs + event.baselineRunId);
  }
  lines.push('', 'This address is on the research alert list of a Pinler workspace.');
  return lines.join('\n');
}

function failureDetails(error) {
  const details = [];
  if (typeof error?.code === 'string' && errorCode.test(error.code)) details.push(error.code);
  if (Number.isInteger(error?.responseCode)) details.push(String(error.responseCode));
  if (!details.length) return '';
  return ' (' + details.join(' ') + ')';
}

export default {
  version: 1,
  capability: 'receive-research-alert',
  id: 'email',
  name: 'Email',
  async deliver(event, { signal }) {
    checkEvent(event);
    const message = {
      from: sender.from,
      to: recipients,
      subject: 'Pinler alert: ' + headline(event),
      text: messageBody(event),
      // A stable ID lets mail clients merge a copy sent again after a replayed delivery.
      messageId: '<' + event.id + '@research-alerts.pinler>',
      headers: { 'Auto-Submitted': 'auto-generated' },
      signal,
    };
    signal.throwIfAborted();
    const transport = nodemailer.createTransport(sender.url, { disableFileAccess: true, disableUrlAccess: true });
    try {
      await transport.sendMail(message);
    } catch (error) {
      signal.throwIfAborted();
      throw new Error('The mail server did not accept the research alert' + failureDetails(error) + '.');
    } finally {
      transport.close();
    }
  },
};
