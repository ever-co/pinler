import { expect, test } from '@playwright/test';

const reportPath = '/print/submissions/test-project';

test('a printed report opened without a session signs in first', async ({ page }) => {
  await page.goto(reportPath);
  await expect(page.getByRole('heading', { name: 'Connect to your workspace' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Reconnect' })).toHaveCount(0);
  await page.getByLabel('Workspace access key').fill(process.env.PINLER_BROWSER_FIXTURE_KEY!);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect(page).toHaveURL(reportPath);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(/submissions report/i);
});

test('the printed report keeps a light page and the wordmark in dark mode', async ({ page }) => {
  await page.goto('/');
  await page.getByLabel('Workspace access key').fill(process.env.PINLER_BROWSER_FIXTURE_KEY!);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.goto(reportPath);
  await expect(page.getByRole('heading', { name: 'Pg Bridge submissions report' })).toBeVisible();
  await expect(page.getByRole('table', { name: 'Submissions' }).getByRole('row')).toHaveCount(3);
  await expect(page.getByRole('row', { name: /Awesome Example/ })).toContainText('Link not followed');
  await page.emulateMedia({ media: 'print', colorScheme: 'dark' });
  const printed = await page.evaluate(() => ({
    page: getComputedStyle(document.body).backgroundColor,
    text: getComputedStyle(document.querySelector('main')!).color,
    wordmark: getComputedStyle(document.querySelector('.brand-letters')!).printColorAdjust,
  }));
  expect(printed).toEqual({ page: 'rgb(255, 255, 255)', text: 'rgb(15, 23, 42)', wordmark: 'exact' });
});

test('the printed report states the product site figures as read', async ({ page }) => {
  await page.goto('/');
  await page.getByLabel('Workspace access key').fill(process.env.PINLER_BROWSER_FIXTURE_KEY!);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.goto(reportPath);
  const site = page.getByRole('region', { name: 'Product site' });
  await expect(site).toContainText('pg-bridge.example.com before the first entry went out on 2026-12-02: 12 referring domains');
  await expect(site).toContainText('Now: 30 referring domains, read 2026-12-06.');
  await expect(site).toContainText('18 more referring domains than before.');
  await expect(site).not.toContainText('Measure');
});
