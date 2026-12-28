// SPDX-License-Identifier: Apache-2.0
import { addresses, keys, expect, test } from '../frame/index.ts';

const api = `${addresses.api}/v1`;
const address = 'https://reviews.example.org/salon-guides/best-booking-apps';
const body = 'Hi Dana,\n\nYou wrote "We tested each app with a small salon team" and Slotwise was built for that team: '
  + 'https://slotwise.example.com/\n\nWould you add it to the list?';

test('prepares every due follow-up from the notice', async ({ page }) => {
  test.setTimeout(120_000);
  const token = keys.mentions;
  const headers = { authorization: 'Bearer ' + token };
  async function call(method, path, data) {
    const response = await page.request.fetch(api + path, { method, headers, data });
    expect(response.ok(), method + ' ' + path + ' ' + await response.text()).toBe(true);
    return response.json();
  }
  const created = await call('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com' });
  const project = '/projects/' + created.id;
  await call('PUT', project + '/outreach/sender', { name: 'Marie Laurent', postalAddress: '1 Example Street' });
  await call('POST', project + '/prospects/import', { addresses: [address] });
  const [prospect] = (await call('GET', project + '/prospects')).prospects;
  await call('POST', project + '/prospects/' + prospect.id + '/check');
  await call('PATCH', project + '/prospects/' + prospect.id, { state: 'shortlisted' });
  const prepared = await call('POST', project + '/pitches', { prospectId: prospect.id });
  const path = project + '/pitches/' + prepared.id;
  const written = await call('PATCH', path, { revision: prepared.revision, subject: 'A tenth app', body });

  // Only a person approves a text that others will read, so this goes through the page.
  await page.goto(project + '/mentions');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const pitches = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Pitches', exact: true }) });
  await pitches.getByRole('button', { name: 'Open the pitch for The 9 best salon booking apps' }).click();
  await pitches.getByRole('button', { name: 'Approve the pitch' }).click();
  await expect(pitches.getByRole('heading', { name: 'Send it yourself' })).toBeVisible();
  await call('POST', path + '/sent', { contentHash: written.contentHash, via: 'mail-app' });

  // A follow-up comes due only days after sending, so the list the panel reads says one is due now.
  await page.route(url => url.pathname.endsWith('/outreach') && url.searchParams.has('limit'), async route => {
    const response = await route.fetch();
    const list = await response.json();
    list.followUpsDue = 1;
    list.threads = list.threads.map(thread => ({ ...thread, followUpDue: true }));
    await route.fulfill({ response, json: list });
  });
  const posted = [];
  await page.route(url => url.pathname.endsWith('/follow-up'), async route => {
    posted.push(new URL(route.request().url()).pathname);
    await route.fulfill({ json: { ...written, origin: 'person' } });
  });

  await page.reload();
  await expect(pitches.getByText('1 follow-up is due.', { exact: false })).toBeVisible();
  await pitches.getByLabel(/^Show/).selectOption('sent');
  await expect(pitches.getByText('1 follow-up is due.', { exact: false })).toBeVisible();
  await expect(pitches.getByRole('button', { name: 'Show sent pitches' })).toHaveCount(0);
  await pitches.getByRole('button', { name: 'Prepare the follow-ups' }).click();
  await expect(pitches.getByText('Prepared 1 follow-up draft. Write it, then approve it.')).toBeVisible();
  await expect(pitches.getByLabel(/^Show/)).toHaveValue('draft');
  expect(posted).toHaveLength(1);
  expect(posted[0]).toMatch(/\/outreach\/[0-9a-f-]{36}\/follow-up$/);
  // The panel keeps reading the list, and a read cut off by the end of the test would fail it.
  await page.unrouteAll({ behavior: 'wait' });
});
