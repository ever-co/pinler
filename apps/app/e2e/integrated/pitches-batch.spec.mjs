// SPDX-License-Identifier: Apache-2.0
import { addresses, keys, expect, test } from '../frame/index.ts';

const api = `${addresses.api}/v1`;
// The stand-in has the same article at every site.
const pages = ['https://reviews.example.org/salon-guides/best-booking-apps',
  'https://guides.example.net/salon-guides/best-booking-apps'];
const body = 'Hi Dana,\n\nYou wrote "We tested each app with a small salon team" and Slotwise was built for that team: '
  + 'https://slotwise.example.com/\n\nWould you add it to the list?';

test('approves several drafts at once, each exactly as shown', async ({ page }) => {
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
  await call('POST', project + '/prospects/import', { addresses: pages });
  const { prospects } = await call('GET', project + '/prospects');
  const drafts = [];
  for (const address of pages) {
    const prospect = prospects.find(item => item.address === address);
    await call('POST', project + '/prospects/' + prospect.id + '/check');
    await call('PATCH', project + '/prospects/' + prospect.id, { state: 'shortlisted' });
    const pitch = await call('POST', project + '/pitches', { prospectId: prospect.id });
    const subject = 'A tenth app for ' + new URL(address).hostname;
    drafts.push(await call('PATCH', project + '/pitches/' + pitch.id, { revision: pitch.revision, subject, body }));
  }

  await page.goto(project + '/mentions');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const pitches = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Pitches', exact: true }) });
  await pitches.locator('summary', { hasText: 'Approve several (2)' }).click();
  const approve = pitches.getByRole('button', { name: /^Approve (the pitches you tick|\d+ pitch)/ });
  await expect(approve).toBeDisabled();
  await expect(pitches.getByText('Subject: A tenth app for guides.example.net')).toBeVisible();
  await expect(pitches.getByText(/^To fix:/)).toHaveCount(0);
  const boxes = pitches.getByRole('checkbox', { name: /^Approve the pitch for / });
  await boxes.nth(0).check();
  await boxes.nth(1).check();
  await expect(approve).toHaveText('Approve 2 pitches');

  // A new postal address rewrites both footers while the boxes stay ticked: the texts in view change, so neither is
  // approved by its new hash.
  await pitches.locator('summary', { hasText: 'Sender' }).click();
  await pitches.getByLabel('Postal address (optional)').fill('2 Example Street');
  await pitches.getByRole('button', { name: 'Save the sender' }).click();
  await expect(pitches.getByText('This text changed after you ticked it. Untick it and read it again.')).toHaveCount(2);
  await approve.click();
  await expect(pitches.getByText(/^No pitch was approved\./)).toBeVisible();
  await expect(pitches.getByLabel(/^Show/)).toContainText(/Draft \(2\)/);

  // The second text changes on the server after the person read it again, so the batch leaves it as a draft.
  await boxes.nth(0).check();
  await boxes.nth(1).check();
  const [, changed] = drafts;
  const current = await call('GET', project + '/pitches/' + changed.id);
  await call('PATCH', project + '/pitches/' + changed.id, { revision: current.revision, subject: 'Another subject' });
  await approve.click();
  await expect(pitches.getByText(/^Approved 1 pitch\. The 9 best salon booking apps stays a draft: The pitch changed/))
    .toBeVisible();
  await expect(pitches.locator('summary', { hasText: 'Approve several' })).toHaveCount(0);
  await expect(pitches.getByLabel(/^Show/)).toContainText(/Approved \(1\)/);
  await expect(pitches.getByLabel(/^Show/)).toContainText(/Draft \(1\)/);
});
