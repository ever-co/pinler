// SPDX-License-Identifier: Apache-2.0
// Waits for spec 031.
import { addresses, keys, expect, test } from '../frame/index.ts';

const body = [
  'Barbers in {{city}} lose chairs to no-shows every week.',
  '',
  '## Streets we cover',
  '',
  '{{#each streets}}- {{this}}',
  '{{/each}}',
  '{{#if streets}}Book a chair on any of these streets in a few taps.{{/if}}',
].join('\n');

test('makes one draft article per row of a page set', async ({ page }) => {
  test.setTimeout(120_000);
  const token = keys.second;
  const headers = { authorization: 'Bearer ' + token };
  const api = `${addresses.api}/v1/projects`;
  const created = await page.request.post(api, { headers, data: { name: 'Slotwise', domain: 'slotwise.example.com' } });
  expect(created.ok()).toBe(true);
  const project = (await created.json()).id;

  await page.goto('/projects/' + project + '/content');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const panel = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Page sets', exact: true }) });
  await expect(panel.getByText('No page set yet')).toBeVisible();
  await panel.getByRole('button', { name: 'New page set' }).click();
  await panel.getByLabel('Page set name').fill('Barbers by city');
  const fields = panel.getByRole('group', { name: /Fields/ });
  await fields.getByLabel('Name', { exact: true }).fill('city');
  await fields.getByLabel(/^Label/).fill('City');
  await fields.getByRole('button', { name: 'Add a field' }).click();
  await fields.getByLabel('Name', { exact: true }).nth(1).fill('streets');
  await fields.getByLabel('Type').nth(1).selectOption('list');
  await expect(panel.getByText('{{city}} {{#each streets}}{{this}}{{/each}}')).toBeVisible();
  await panel.getByLabel(/^Headline/).fill('Online booking for barbers in {{city}}');
  await panel.getByLabel(/^Meta description/).fill('Book a barber in {{city}} online and stop losing chairs to no-shows.');
  await panel.getByLabel(/^Page in Markdown/).fill(body);
  await panel.getByRole('button', { name: 'Create the page set' }).click();

  const set = panel.locator('article.plan-item', { has: page.getByRole('heading', { name: 'Barbers by city' }) });
  await expect(set.getByText('0 rows · 0 made')).toBeVisible();
  await set.getByLabel(/^Rows to add/).fill('City,Streets,County\nLeeds,Briggate | Call Lane,West Yorkshire\nBristol,,Avon\n,Mill Lane,\n');
  await set.getByRole('button', { name: 'Add the rows' }).click();
  await expect(set.getByText('2 rows added. 1 row left out:')).toBeVisible();
  await expect(set.getByText('The County column names no field, so its values were not added.')).toBeVisible();
  await expect(set.getByText('Line 4: It needs a value for "city".')).toBeVisible();
  await expect(set.getByText('2 rows · 0 made')).toBeVisible();

  const rows = set.getByRole('table', { name: 'Rows' });
  const leeds = rows.getByRole('row').filter({ hasText: 'Leeds' });
  await expect(leeds.getByRole('cell', { name: 'Briggate, Call Lane' })).toBeVisible();
  await leeds.getByRole('button', { name: 'Preview' }).click();
  const preview = set.getByLabel('Page preview');
  await expect(preview.getByRole('heading', { name: 'Online booking for barbers in Leeds' })).toBeVisible();
  await expect(preview.getByText('/online-booking-for-barbers-in-leeds')).toBeVisible();
  await expect(preview.locator('pre')).toContainText('- Briggate\n- Call Lane');

  await set.getByRole('button', { name: 'Make the pages' }).click();
  await expect(set.getByText('2 draft articles made.')).toBeVisible();
  await expect(set.getByText('2 rows · 2 made')).toBeVisible();
  await expect(set.getByText('Every row has its draft. Drafts wait in Articles for your approval.')).toBeVisible();
  await expect(rows.getByRole('cell', { name: 'Draft made' })).toHaveCount(2);

  const articles = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Articles', exact: true }) });
  const bristol = articles.locator('article.plan-item', { hasText: 'Online booking for barbers in Bristol' });
  await bristol.getByRole('button', { name: 'Open' }).click();
  await expect(bristol.getByText('a page set', { exact: true })).toBeVisible();
});
