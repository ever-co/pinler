// SPDX-License-Identifier: Apache-2.0
// Waits for spec 027.
import { addresses, keys, expect, test, openPage } from '../frame/index.ts';

test('saves, revises, archives and reopens both reports inside their original project', async ({ page }) => {
  test.setTimeout(90_000);
  const token = keys.second;
  const headers = { authorization: 'Bearer ' + token };
  const api = `${addresses.api}/v1/projects`;
  async function create(name: string, domain: string) {
    const response = await page.request.post(api, { headers, data: { name, domain } });
    expect(response.ok()).toBe(true);
    return (await response.json()).id as string;
  }
  const project = await create('Field studies', 'example.org'),
    sibling = await create('Separate library', 'example.net');
  const base = '/projects/' + project;
  async function audit(html: string) {
    const response = await page.request.post(api + '/' + project + '/runs', {
      headers,
      data: { providerId: 'page-audit', capability: 'audit', input: { url: 'https://example.org/guide', html } }
    });
    const id = (await response.json()).id as string;
    await expect
      .poll(
        async () => (await (await page.request.get(api + '/' + project + '/runs/' + id, { headers })).json()).status
      )
      .toBe('completed');
    return id;
  }
  const before = await audit('<h1>Guide</h1>'),
    after = await audit('<title>Field guide</title><h1>Guide</h1>');
  await page.goto(base + '/answer-cohorts');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  for (const [label, date] of [
    ['baseline from', '2025-01-01'],
    ['baseline to', '2025-01-31'],
    ['current from', '2025-02-01'],
    ['current to', '2025-02-28']
  ] as const)
    await page.getByLabel(label, { exact: true }).fill(date);
  await page.getByRole('button', { name: 'Compare windows' }).click();
  await page.getByText('Save this view', { exact: true }).click();
  await page.getByLabel('View name', { exact: true }).fill('Winter citations');
  await page.getByRole('button', { name: 'Save view', exact: true }).click();
  const open = page.getByRole('link', { name: 'Open saved report' });
  await expect(open).toBeVisible();
  const savedId = new URL((await open.getAttribute('href'))!, 'http://localhost').searchParams.get('view')!;
  await page.getByRole('link', { name: 'Manage saved views' }).click();
  const row = (name: string) =>
    page.getByRole('article').filter({ has: page.getByRole('heading', { name, exact: true }) });
  await row('Winter citations').getByRole('button', { name: 'Rename' }).click();
  const external = await page.request.patch(api + '/' + project + '/saved-views/' + savedId, {
    headers,
    data: { revision: 1, name: 'Team revision' }
  });
  expect(external.status()).toBe(200);
  await page.getByLabel('New view name').fill('Stale change');
  await page.getByRole('button', { name: 'Save name' }).click();
  await expect(page.getByRole('alert').filter({ hasText: 'This saved view changed' })).toBeVisible();
  await expect(row('Stale change')).toHaveCount(0);
  await row('Team revision').getByRole('button', { name: 'Rename' }).click();
  await page.getByLabel('New view name').fill('Winter brand citations');
  await page.getByRole('button', { name: 'Save name' }).click();
  await row('Winter brand citations').getByRole('link', { name: 'Open report' }).click();
  await expect(page.getByLabel('baseline from')).toHaveValue('2025-01-01');
  await page.getByLabel('current to').fill('2025-03-05');
  await page.getByRole('button', { name: 'Compare windows' }).click();
  await page.getByText('Saved view · Winter brand citations', { exact: true }).click();
  await page.getByRole('button', { name: 'Update saved view' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Saved Winter brand citations' })).toBeVisible();
  await page.getByRole('link', { name: 'Manage saved views' }).click();
  await expect(row('Winter brand citations')).toContainText('2025-03-05');
  await page.getByRole('link', { name: 'Audit history', exact: true }).click();
  await page.getByLabel('From', { exact: true }).fill('2025-01-01');
  await page.getByRole('button', { name: 'Apply dates' }).click();
  const auditRow = (id: string) =>
    page.getByRole('article').filter({ has: page.getByRole('link', { name: new RegExp(id.slice(0, 8)) }) });
  await auditRow(before).getByRole('button', { name: 'Use as baseline' }).click();
  await auditRow(after).getByRole('button', { name: 'Use as current' }).click();
  await page.getByText('Save this view', { exact: true }).click();
  await page.getByLabel('View name', { exact: true }).fill('Field guide revisions');
  await page.getByRole('button', { name: 'Save view', exact: true }).click();
  await expect(open).toBeVisible();
  await page.getByRole('link', { name: 'Manage saved views' }).click();
  await expect(row('Field guide revisions')).toContainText('Baseline selected');
  await page.screenshot({ path: test.info().outputPath('saved-views-desktop.png'), fullPage: true });
  await row('Field guide revisions').getByRole('button', { name: 'Archive' }).click();
  await expect(row('Field guide revisions')).toHaveCount(0);
  await page.getByLabel('Show').selectOption('archived');
  await expect(row('Field guide revisions')).toBeVisible();
  await row('Field guide revisions').getByRole('button', { name: 'Restore' }).click();
  await expect(page.getByRole('heading', { name: 'No archived views' })).toBeVisible();
  await page.getByLabel('Show').selectOption('active');
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await expect(row('Field guide revisions')).toBeVisible();
  await page.screenshot({ path: test.info().outputPath('saved-views-mobile.png'), fullPage: true });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await row('Field guide revisions').getByRole('link', { name: 'Open report' }).click();
  await expect(page.getByLabel('From', { exact: true })).toHaveValue('2025-01-01');
  await expect(page.getByRole('heading', { name: 'Page findings' })).toBeVisible();
  await expect(page.getByText('No longer reported', { exact: true })).toBeVisible();
  await page.getByLabel('Project', { exact: true }).selectOption(sibling);
  await openPage(page, 'saved-views');
  await expect(page.getByRole('heading', { name: 'No saved views yet' })).toBeVisible();
  await page.goto('/projects/' + sibling + '/answer-cohorts?view=' + savedId);
  await expect(page.getByRole('alert').filter({ hasText: 'Saved view unavailable' })).toBeVisible();
  await expect(page.getByText('Winter brand citations')).toHaveCount(0);
  for (let n = 0; n < 10; n++)
    await page.request.post(api + '/' + project + '/saved-views', {
      headers,
      data: { name: 'Archive series ' + n, report: 'audit-history', filters: {} }
    });
  await page.goto(base + '/saved-views');
  await page.getByRole('button', { name: 'Next views' }).click();
  await expect(row('Winter brand citations')).toBeVisible();
  await expect(page.getByText('Page 2', { exact: true })).toBeVisible();
});
