import { expect, test } from '@playwright/test';

test('reads measured rank coverage and opens the same recorded observation from the overview and Ever SI', async ({ page }) => {
  test.setTimeout(75_000);
  const token = process.env.PINLER_BROWSER_SECOND_KEY!;
  const projects = 'http://127.0.0.1:14310/v1/projects';
  const headers = { Authorization: 'Bearer ' + token };
  const created = await page.request.post(projects, { headers, data: { name: 'Organic observations', domain: 'example.org' } });
  expect(created.status()).toBe(201);
  const { id } = await created.json();
  const root = projects + '/' + id;
  const cases = [
    ['legacy empty', 'unknown', 'Position unknown'],
    ['site listed', 'found-without-position', 'Site listed without a position'],
    ['invalid historical position', 'found-without-position', 'Site listed without a position'],
    ['empty results', 'empty-results', 'No organic results returned'],
    ['partial results', 'partial-results', 'Partial organic results'],
    ['numeric rank', 'ranked', 'Position 5'],
    ['recorded absence', 'outside-observed', 'Absent from 8 inspected results']
  ] as const;
  const ids = new Map<string, string>();
  for (const [keyword] of cases) {
    const response = await page.request.post(root + '/runs', { headers, data: {
      providerId: 'rank-archive-fixture', capability: 'rank', input: { keyword }
    } });
    expect(response.status()).toBe(202);
    const run = await response.json();
    ids.set(keyword, run.id);
    await expect.poll(async () => (await (await page.request.get(root + '/runs/' + run.id, { headers })).json()).status)
      .toBe('completed');
  }
  const metrics = await (await page.request.get(root + '/dashboard', { headers })).json();
  const separate = await page.request.get(root + '/dashboard', { headers: { Authorization: 'Bearer ' + process.env.PINLER_BROWSER_FIXTURE_KEY } });
  expect(separate.status()).toBe(404);
  await page.goto('/projects/' + id + '/overview');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Disconnect' })).toBeVisible();
  await page.goto('/projects/' + id + '/overview');
  const table = page.getByRole('table').filter({ has: page.getByRole('columnheader', { name: 'Latest position' }) });
  for (const [keyword, status, label] of cases) {
    const result = metrics.organicRanks.find((row: {keyword: string}) => row.keyword === keyword);
    expect(result.latestEvidence).toMatchObject({ runId: ids.get(keyword), index: 1, status });
    expect(result.rankedSamples).toBe(keyword === 'numeric rank' ? 1 : 0);
    expect(result.bestPosition).toBe(keyword === 'numeric rank' ? 5 : null);
    const row = table.getByRole('row').filter({ has: page.locator('td:first-child').filter({ hasText: keyword }) });
    await expect(row.getByRole('link', { name: label })).toHaveAttribute('href', /-observation-1$/);
  }
  await table.screenshot({ path: test.info().outputPath('rank-evidence-desktop.png') });
  await table.getByRole('link', { name: 'Absent from 8 inspected results' }).click();
  await expect(page.locator('li:focus')).toContainText('recorded absence');
  const href = new URL(page.url());
  await page.getByRole('button', { name: 'Ever SI', exact: true }).click();
  const si = page.getByRole('complementary', { name: 'Ever SI', exact: true });
  await si.getByRole('button', { name: 'Summarize visibility' }).click();
  await expect(si.getByRole('log')).toContainText('Absent from 8 inspected results');
  await expect(si.getByRole('link', { name: 'Rank evidence for recorded absence' })).toHaveAttribute('href', href.pathname + href.hash);
  await page.setViewportSize({ width: 320, height: 800 });
  await si.screenshot({ path: test.info().outputPath('rank-evidence-mobile.png') });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
});
