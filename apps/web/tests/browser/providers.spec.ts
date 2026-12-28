import { test, expect } from '@playwright/test';

test('manages a tenant connection and binds Google consent to the initiating browser', async ({ page }) => {
  await page.goto('/providers');
  await page.getByLabel('Workspace access key').fill(process.env.PINLER_BROWSER_FIXTURE_KEY!);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Provider capabilities' })).toBeVisible();
  const row = page.locator('#provider-search-console');
  await row.getByText('Manage Google search performance').click();
  await row.getByLabel(/Access token/).fill('disposable-connection-test');
  await row.getByRole('button', { name: 'Save connection settings' }).click();
  await expect(row.getByText(/Saved · enter a value to replace/)).toBeVisible();
  await expect(row.getByLabel(/Access token/)).toHaveValue('');
  await row.getByRole('button', { name: 'Disable provider' }).click();
  await expect(row.getByText('Disabled for this workspace')).toBeVisible();
  await row.getByRole('button', { name: 'Enable provider' }).click();
  await row.getByRole('button', { name: 'Disconnect provider' }).click();
  await row.getByRole('button', { name: 'Confirm disconnect' }).click();
  await expect(row.getByText('Disabled for this workspace')).toBeVisible();
  await row.getByRole('button', { name: 'Enable provider' }).click();
  await page.route('https://accounts.google.com/**', async (route) => {
    const state = new URL(route.request().url()).searchParams.get('state');
    const location =
      'http://localhost:14311/oauth/google/callback?state=' + encodeURIComponent(state!) + '&code=fixture-code';
    await route.fulfill({ status: 302, headers: { location } });
  });
  await row.getByRole('button', { name: 'Connect Google account' }).click();
  await expect(page.getByText(/Google account connected/)).toBeVisible();
  const details = row.locator('details');
  if (!(await details.evaluate((e) => e.hasAttribute('open'))))
    await row.getByText('Manage Google search performance').click();
  await row.getByRole('button', { name: 'List accessible properties' }).click();
  await row.getByRole('combobox', { name: 'Accessible property' }).selectOption('https://example.org/');
  await expect(row.getByLabel(/Site property/)).toHaveValue('https://example.org/');
  await row.getByRole('button', { name: 'Save connection settings' }).click();
  await page.goto('/oauth/google/callback?state=not-a-bound-state&code=unusable');
  await expect(page.getByText(/This authorization has expired/)).toBeVisible();
});

test('opens a link to one provider on its row', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 560 });
  await page.goto('/providers');
  await page.getByLabel('Workspace access key').fill(process.env.PINLER_BROWSER_FIXTURE_KEY!);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Provider capabilities' })).toBeVisible();
  await page.goto('about:blank');
  await page.goto('/providers#provider-search-console');
  const row = page.locator('#provider-search-console');
  await expect(row).toBeInViewport();
});
