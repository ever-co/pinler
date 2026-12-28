import { expect, test } from '@playwright/test';

test('follows dated saved audits across history pages to exact checked findings', async ({ page, browser }) => {
  test.setTimeout(90_000);
  const token = process.env.PINLER_BROWSER_SECOND_KEY!;
  const headers = { Authorization: 'Bearer ' + token };
  const endpoint = 'http://127.0.0.1:14310/v1/projects';
  const project = await page.request.post(endpoint, {
    headers,
    data: { name: 'Field guide archive', domain: 'example.org' }
  });
  expect(project.ok()).toBe(true);
  const { id } = await project.json();
  const url = 'https://example.org/field-guide';
  const baselineHtml = '<html><h1>Field guide</h1><script type="application/ld+json">{broken</script></html>';
  const currentHtml = '<html><title>Field guide</title><main>Inspection steps</main></html>';
  async function save(href: string, html: string) {
    const run = await page.request.post(endpoint + '/' + id + '/runs', {
      headers,
      data: { providerId: 'page-audit', capability: 'audit', input: { url: href, html } }
    });
    expect(run.status()).toBe(202);
    const { id: runId } = await run.json();
    await expect
      .poll(
        async () => (await (await page.request.get(endpoint + '/' + id + '/runs/' + runId, { headers })).json()).status
      )
      .toBe('completed');
    return runId as string;
  }
  const baseline = await save(url, baselineHtml);
  let other = '';
  for (let n = 1; n <= 9; n++) other = await save(url + '/appendix-' + n, currentHtml);
  const current = await save(url, currentHtml);
  await page.goto('/projects/' + id + '/overview');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByRole('link', { name: 'Audit history' }).click();
  const entry = (runId: string) =>
    page.getByRole('article').filter({ has: page.getByRole('link', { name: new RegExp(runId.slice(0, 8)) }) });
  await entry(current).getByRole('button', { name: 'Use as current' }).click();
  await entry(other).getByRole('button', { name: 'Use as baseline' }).click();
  await expect(page.getByText(/different recorded scopes/)).toBeVisible();
  await page.getByRole('button', { name: 'Older audits' }).click();
  await entry(baseline).getByRole('button', { name: 'Use as baseline' }).click();
  const changes = page.getByRole('article').filter({ has: page.getByRole('heading', { name: url, exact: true }) });
  const title = changes.getByRole('listitem').filter({ hasText: 'Set one descriptive page title' });
  await expect(title).toContainText('No longer reported');
  await expect(changes.getByRole('listitem').filter({ hasText: 'Identify the main topic' })).toContainText(
    'Newly reported'
  );
  await expect(changes.getByRole('listitem').filter({ hasText: 'Review the search snippet' })).toContainText(
    'Reported in both'
  );
  await expect(changes.getByRole('listitem').filter({ hasText: 'Repair invalid structured data' })).toContainText(
    'Change unknown'
  );
  await entry(baseline).getByText('Recorded scope', { exact: true }).click();
  await expect(entry(baseline)).toContainText('Remaining in queue');
  await expect(entry(baseline)).toContainText('Not applicable');
  await entry(baseline).getByRole('link', { name: 'View comparison' }).click();
  await expect(page.getByRole('heading', { name: 'Compare two audits' })).toBeInViewport();
  await page.screenshot({ path: test.info().outputPath('audit-history-desktop.png'), fullPage: true });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await expect(page.getByRole('combobox', { name: 'View' })).toHaveValue('audit-history');
  await page.screenshot({ path: test.info().outputPath('audit-history-mobile.png'), fullPage: true });
  await page.setViewportSize({ width: 320, height: 640 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  const evidence = title.getByRole('link', { name: /Current evidence/ });
  const href = (await evidence.getAttribute('href'))!;
  await evidence.click();
  await expect(page).toHaveURL(new RegExp(current + '#run-' + current + '-observation-'));
  await expect(page.locator(href.slice(href.indexOf('#')))).toContainText('Page title');
  await expect(page.locator(href.slice(href.indexOf('#')))).toBeInViewport();
  const origin = new URL(page.url()).origin;
  const foreign = await browser.newContext({ baseURL: origin });
  try {
    const report = '/api/research/projects/' + id + '/audit-history/' + baseline + '/compare/' + current;
    expect((await foreign.request.get(report)).status()).toBe(401);
    await foreign.request.post('/api/session', {
      headers: { origin },
      data: { token: process.env.PINLER_BROWSER_FIXTURE_KEY }
    });
    expect((await foreign.request.get(report)).status()).toBe(404);
  } finally {
    await foreign.close();
  }
  await page.getByRole('combobox', { name: 'View' }).selectOption('audit-history');
  await page.getByLabel('To', { exact: true }).fill('2004-01-01');
  await page.getByRole('button', { name: 'Apply dates' }).click();
  await expect(page.getByRole('heading', { name: 'No audits in this period' })).toBeVisible();
  await page.getByRole('button', { name: 'Ever SI', exact: true }).click();
  const chat = page.getByRole('complementary', { name: 'Ever SI', exact: true });
  await chat.getByRole('button', { name: 'Review recent site audits' }).click();
  await expect(chat.getByRole('log')).toContainText('HTML snapshot');
  await expect(chat.locator('a[href$="/runs/' + current + '"]')).toBeVisible();
});
