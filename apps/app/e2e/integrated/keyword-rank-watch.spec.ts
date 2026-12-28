// SPDX-License-Identifier: Apache-2.0
// Waits for spec 024.
import { addresses, expect, expectSignedIn, keys, test } from '../frame/index.ts';

test('saves a discovered keyword with its source and selected rank device', async ({ page }) => {
  const token = keys.keywords;
  const headers = { Authorization: 'Bearer ' + token };
  const api = `${addresses.api}/v1`;
  const created = await page.request.post(api + '/projects', { headers, data: {
    name: 'Keyword follow-up', domain: 'example.org', market: 'US', language: 'en'
  } });
  const { id } = await created.json();
  const project = api + '/projects/' + id;
  const research = await page.request.post(project + '/runs', { headers, data: {
    providerId: 'rank-archive-fixture', capability: 'keywords', input: {}
  } });
  const run = await research.json();
  const destination = '/projects/' + id + '/runs/' + run.id;
  await page.goto(destination);
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expectSignedIn(page);
  await page.goto(destination);
  const row = page.locator('li').filter({ has: page.getByRole('heading', { name: 'installation guide near me' }) });
  await row.getByRole('button', { name: 'Track keyword' }).click();
  const draft = row.getByRole('form');
  await expect(draft).toContainText('No configured rank provider');
  await expect(draft.getByRole('link', { name: 'Manage providers' })).toHaveAttribute('href', '/projects/' + id + '/providers');
  const enabled = await page.request.patch(api + '/providers/serpapi/settings', { headers,
    data: { enabled: true, credentials: { apiKey: 'local-only-fixture' } } });
  expect(enabled.ok()).toBeTruthy();
  await page.reload();
  await row.getByRole('button', { name: 'Track keyword' }).click();
  await expect(row).toContainText('Search volume · Unavailable');
  await expect(draft).toContainText('GB · en');
  await expect(draft.getByRole('button', { name: 'Save rank watch' })).toBeDisabled();
  await draft.getByLabel('Rank provider').selectOption('serpapi');
  await expect(draft.getByRole('button', { name: 'Save rank watch' })).toBeDisabled();
  await draft.getByLabel('Rank device').selectOption('mobile');
  await draft.getByRole('button', { name: 'Save rank watch' }).click();
  await expect(page).toHaveURL(/\/watchlist#watch-/);
  const item = page.locator('article.plan-item').filter({ has: page.getByRole('heading', { name: 'installation guide near me' }) });
  await expect(item).toContainText('GB · en · mobile');
  await page.reload();
  await item.getByRole('link', { name: 'Source keyword' }).click();
  await expect(page.locator('li:focus')).toContainText('installation guide near me');
  expect(await (await page.request.get(project + '/runs', { headers })).json()).toHaveLength(1);
  expect(await (await page.request.get(project + '/schedules', { headers })).json()).toHaveLength(0);
});
