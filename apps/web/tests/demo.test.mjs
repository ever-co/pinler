import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { demoAccessKey, demoRoleOf, demoSecret, demoSignUpUrl } from '../src/lib/demo.mjs';

const secret = 'x'.repeat(32);
const demo = { resetHours: 24, roles: [
  { id: 'marketing-lead', label: 'Marketing lead', description: 'One brand.' },
  { id: 'founder', label: 'Founder', description: 'One product.' },
] };

test('the web server derives the same role key as the API', () => {
  assert.equal(demoAccessKey(secret, 'founder'), '2-PqOaudZh85rIeOYqTlNaOZWToO-ZgvWYkOLThsl7Q');
});

test('demo sign-in exists only with the switch on and a long secret', () => {
  assert.equal(demoSecret({ PINLER_DEMO_SECRET: secret }), null);
  assert.equal(demoSecret({ PINLER_DEMO: 'true', PINLER_DEMO_SECRET: 'short' }), null);
  assert.equal(demoSecret({ PINLER_DEMO: 'true', PINLER_DEMO_SECRET: secret }), secret);
});

test('the workspace names the demo role only for a role key', () => {
  const env = { PINLER_DEMO: 'true', PINLER_DEMO_SECRET: secret };
  assert.equal(demoRoleOf(demoAccessKey(secret, 'founder'), demo, env)?.label, 'Founder');
  assert.equal(demoRoleOf('another-workspace-access-key-0123456789', demo, env), null);
  assert.equal(demoRoleOf({ session: 'account' }, demo, env), null);
  assert.equal(demoRoleOf(demoAccessKey(secret, 'founder'), demo, { PINLER_DEMO_SECRET: secret }), null);
});

test('the sign-up link accepts only an https address', () => {
  assert.equal(demoSignUpUrl({}), 'https://app.pinler.com/account/sign-in?mode=signup');
  assert.equal(demoSignUpUrl({ PINLER_DEMO_SIGN_UP_URL: 'https://pinler.example/start' }), 'https://pinler.example/start');
  assert.equal(demoSignUpUrl({ PINLER_DEMO_SIGN_UP_URL: 'javascript:alert(1)' }), 'https://app.pinler.com/account/sign-in?mode=signup');
});
