// SPDX-License-Identifier: Apache-2.0
// Waits for spec 024.
import { addresses, keys, expect, test } from '../frame/index.ts';

test('researches indexed domains and monthly source mentions through a signed-in workspace', async ({
  page
}) => {
  test.setTimeout(75_000);
  const key = keys.market;
  const api = `${addresses.api}/v1`;
  const headers = { Authorization: 'Bearer ' + key };
  const setup = await page.request.patch(api + '/providers/dataforseo/settings', {
    headers,
    data: {
      enabled: true,
      credentials: { login: 'market-test', password: 'market-test-fixture' }
    }
  });
  expect(setup.status()).toBe(200);
  await page.goto('/');
  await page.getByLabel('Workspace access key').fill(key);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByLabel('Project name').fill('Market index research');
  await page.getByLabel('Site domain').fill('library.example.test');
  await page.getByRole('button', { name: 'Create project' }).click();
  const research = page.getByRole('link', { name: 'New research', exact: true }).last();
  await research.click();
  const projectId = new URL(page.url()).pathname.split('/')[2];
  async function choose(operation: string) {
    await page.getByRole('combobox', { name: 'Provider', exact: true }).selectOption('dataforseo');
    await page
      .getByRole('combobox', { name: 'Operation', exact: true })
      .selectOption({ label: operation });
  }
  async function submit() {
    await page.getByRole('button', { name: 'Estimate one run' }).click();
    await expect(page.getByRole('status').filter({ hasText: '1 supplier call' })).toBeVisible();
    await page.getByRole('button', { name: 'Run research', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Observations' })).toBeVisible();
  }
  const row = (name: string) =>
    page.locator('.observations li').filter({ has: page.getByRole('heading', { name, exact: true }) });
  async function metric(name: string, label: string, value: string) {
    const definition = row(name)
      .locator('dl div')
      .filter({ has: page.locator('dt', { hasText: label }) });
    await expect(definition.locator('dd')).toHaveText(value);
  }
  await choose('Market source domains');
  await page.getByLabel('Buyer topic').fill('inventory forecasting');
  await submit();
  await metric('library.example.test', 'Indexed mentions', '18');
  await metric('library.example.test', 'AI search volume', '2,100');
  await metric('archive.example.test', 'Indexed mentions', '0');
  await metric('archive.example.test', 'AI search volume', 'Unavailable');
  await expect(row('search-only.example.test')).toHaveCount(0);
  await metric('Supplier requests', 'Rows returned', '2');
  const filter = page.getByRole('combobox', { name: 'Filter by type' });
  await filter.selectOption({ label: 'Index receipt' });
  await expect(row('library.example.test')).toHaveCount(0);
  await filter.selectOption({ label: 'All types' });
  await row('library.example.test').getByText('Observation details').click();
  await expect(row('library.example.test').locator('pre')).toContainText('supplier-answer-index');
  await page.screenshot({ path: test.info().outputPath('source-domains.png'), fullPage: true });
  await page.getByRole('button', { name: 'Prepare brief' }).click();
  await page.getByText('Read brief').first().click();
  await metric('library.example.test', 'Indexed mentions', '18');
  await research.click();
  await choose('Monthly source mentions');
  await page
    .getByRole('combobox', { name: /Indexed answer platform/ })
    .selectOption({ label: 'ChatGPT' });
  await page.getByLabel('Start date').fill('2025-09-01');
  await page.getByLabel('End date').fill('2025-11-30');
  await submit();
  await metric('2025-09', 'Indexed mentions', '0');
  await metric('2025-09', 'AI search volume', '0');
  await metric('2025-11', 'Indexed mentions', '4');
  await metric('2025-11', 'AI search volume', 'Unavailable');
  await metric('Supplier requests', 'Index platform', 'ChatGPT');
  await expect(row('2025-10')).toHaveCount(0);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ colorScheme: 'dark' });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
  await page.screenshot({ path: test.info().outputPath('monthly-source-mentions.png'), fullPage: true });
  const dashboard = await page.request.get(api + '/projects/' + projectId + '/dashboard', { headers });
  expect(dashboard.status()).toBe(200);
  expect((await dashboard.json()).answerCoverage).toEqual([]);
});
