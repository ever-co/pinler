// SPDX-License-Identifier: Apache-2.0
// Waits for spec 027.
import { addresses, keys, expect, test } from '../frame/index.ts';

test('opens a scoped campaign and follows a cross-page change to stored audit evidence', async ({ page, browser }) => {
  test.setTimeout(90_000);
  const token = keys.second;
  const headers = { Authorization: 'Bearer ' + token };
  const endpoint = `${addresses.api}/v1/projects`;
  const response = await page.request.post(endpoint, {
    headers, data: { name: 'Handbook campaign', domain: 'example.org' }
  });
  expect(response.status()).toBe(201);
  const { id: project } = await response.json();
  const base = '/projects/' + project;
  const url = 'https://example.org/handbook';
  const before = '<html><h1>Handbook</h1><script type="application/ld+json">{broken</script></html>';
  const after = '<html><title>Handbook</title><main>Inspection steps</main></html>';
  async function capture(html: string, subject = url) {
    const run = await page.request.post(endpoint + '/' + project + '/runs', {
      headers, data: { providerId: 'page-audit', capability: 'audit', input: { url: subject, html } }
    });
    expect(run.status()).toBe(202);
    const { id } = await run.json();
    await expect.poll(async () => (await (await page.request.get(endpoint + '/' + project + '/runs/' + id, { headers })).json()).status)
      .toBe(html ? 'completed' : 'failed');
    return id as string;
  }
  const first = await capture(before);
  const baseline = await capture(before);
  const changed = await capture(after);
  let anchor = '';
  for (let n = 0; n < 8; n++) anchor = await capture(after);
  const failed = await capture(''); // The snapshot fails local validation before any page can be fetched.
  const other = await capture(after, url + '/appendix');

  await page.goto(base + '/overview');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByRole('link', { name: 'Audit history' }).click();
  const from = '2004-01-01';
  await page.getByLabel('From', { exact: true }).fill(from);
  await page.getByRole('button', { name: 'Apply dates' }).click();
  await page.getByRole('article').filter({ has: page.locator('a[href$="/' + anchor + '"]') })
    .getByRole('link', { name: 'View campaign trend' }).click();
  await expect(page).toHaveURL(new RegExp('campaign=' + anchor + '&from=' + from));
  const table = page.getByRole('table', { name: 'Audits in this campaign' });
  const row = (id: string) => table.getByRole('row').filter({ has: page.locator('a[href$="/' + id + '"]') });
  await expect(table.getByRole('row')).toHaveCount(11);
  await expect(table.locator('a[href$="/' + other + '"]')).toHaveCount(0);
  await expect(row(failed)).toContainText('No completed coverage');
  await expect(row(failed)).toContainText('Comparison requires a completed audit');
  await expect(row(failed).getByRole('cell').getByText('Unknown', { exact: true })).toHaveCount(2);
  await expect(row(anchor).getByRole('cell').nth(3)).toHaveText(/0$/);
  await expect(row(changed).getByRole('cell').nth(3)).toHaveText(/1$/);
  await expect(row(changed).getByRole('cell').nth(4)).toHaveText(/1$/);
  await expect(row(changed).getByRole('cell').nth(5)).toHaveText(/1$/);
  await page.getByText('Campaign scope', { exact: true }).click();
  await expect(page.getByRole('link', { name: anchor.slice(0, 8), exact: true })).toHaveAttribute('href', base + '/runs/' + anchor);
  await page.getByText('Campaign scope', { exact: true }).click();
  await page.screenshot({ path: test.info().outputPath('campaign-desktop.png') });

  await page.getByRole('link', { name: 'Older campaign audits' }).click();
  await expect(page).toHaveURL(/from=2004-01-01&offset=10/);
  await page.reload();
  await expect(table.getByRole('row')).toHaveCount(3);
  await expect(row(first)).toContainText('No earlier completed audit in this period');
  await expect(row(first).getByRole('button')).toHaveCount(0);
  await page.getByRole('link', { name: 'Newer campaign audits' }).click();
  await row(changed).getByRole('button', { name: /Compare findings/ }).click();
  await expect(page.getByRole('heading', { name: 'Selected comparison' })).toBeFocused();
  await expect(page.getByRole('link', { name: 'Baseline audit ' + baseline.slice(0, 8) })).toHaveAttribute('href', base + '/runs/' + baseline);
  await expect(page.getByRole('link', { name: 'Current audit ' + changed.slice(0, 8) })).toHaveAttribute('href', base + '/runs/' + changed);
  const title = page.getByRole('listitem').filter({ hasText: 'Set one descriptive page title' });
  await expect(title).toContainText('No longer reported');
  await expect(page.getByRole('listitem').filter({ hasText: 'Repair invalid structured data' })).toContainText('Change unknown');
  await page.screenshot({ path: test.info().outputPath('campaign-evidence.png') });
  const target = title.getByRole('link', { name: /Current evidence/ });
  const evidence = (await target.getAttribute('href'))!;
  await target.click();
  await expect(page.locator(evidence.slice(evidence.indexOf('#')))).toContainText('Page title');
  await page.goBack();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await row(anchor).scrollIntoViewIfNeeded();
  await expect(row(anchor).getByText('Comparable pages', { exact: true })).toBeVisible();
  await page.screenshot({ path: test.info().outputPath('campaign-mobile.png') });
  await page.setViewportSize({ width: 320, height: 640 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  await page.getByLabel('To', { exact: true }).fill('2003-01-01');
  await page.getByRole('button', { name: 'Apply dates' }).click();
  await expect(page.getByRole('alert').filter({ hasText: 'end date' })).toBeVisible();
  await page.getByLabel('To', { exact: true }).fill(from);
  await page.getByRole('button', { name: 'Apply dates' }).click();
  await expect(page.getByRole('heading', { name: 'No campaign audits in this period' })).toBeVisible();
  await page.getByRole('link', { name: 'Back to audit history' }).click();
  await expect(page.getByRole('heading', { name: 'Audit timeline' })).toBeVisible();
  const origin = new URL(page.url()).origin;
  const foreign = await browser.newContext({ baseURL: origin });
  try {
    const report = '/api/research' + base + '/audit-campaign?anchorRunId=' + anchor;
    expect((await foreign.request.get(report)).status()).toBe(401);
    await foreign.request.post('/api/session', {
      headers: { origin }, data: { token: keys.fixture }
    });
    expect((await foreign.request.get(report)).status()).toBe(404);
  } finally {
    await foreign.close();
  }
});
