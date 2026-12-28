import assert from 'node:assert/strict';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { AlertSinks } from '../dist/alert-sinks.js';

function bundled(name) {
  return fileURLToPath(new URL('../../../packages/plugins/' + name + '/index.mjs', import.meta.url));
}

test('the bundled alert sinks load from operator settings and list by name for granted tenants', () => {
  process.env.PINLER_ALERT_TELEGRAM_BOT_TOKEN = '123456:fixture-token';
  process.env.PINLER_ALERT_TELEGRAM_CHAT_ID = '-1001234567890';
  process.env.PINLER_ALERT_SLACK_WEBHOOK_URL = 'https://hooks.slack.com/services/T0/B0/fixture';
  process.env.PINLER_ALERT_EMAIL_SMTP_URL = 'smtp://127.0.0.1:2525';
  process.env.PINLER_ALERT_EMAIL_FROM = 'Pinler <research@example.com>';
  process.env.PINLER_ALERT_EMAIL_TO = 'marie@example.com';
  process.env.PINLER_ALERT_SINK_MODULES = [bundled('alert-telegram'), bundled('alert-slack'), bundled('alert-email')].join(
    ',',
  );
  process.env.PINLER_ALERT_SINK_GRANTS = JSON.stringify({ main: ['telegram', 'slack', 'email'] });
  const sinks = new AlertSinks();
  assert.deepEqual(
    sinks.list('main').map(({ id, name, external }) => ({ id, name, external })),
    [
      { id: 'inbox', name: 'Project inbox', external: false },
      { id: 'telegram', name: 'Telegram chat', external: true },
      { id: 'slack', name: 'Slack channel', external: true },
      { id: 'email', name: 'Email', external: true },
    ],
  );
  assert.deepEqual(
    sinks.list('other').map(({ id }) => id),
    ['inbox'],
  );
  assert.equal(sinks.get('other', 'telegram'), undefined);
});
