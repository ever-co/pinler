// SPDX-License-Identifier: Apache-2.0
// Waits for spec 029.
import { expect, test } from '../frame/index.ts';

const badgeId = 'plb_' + 'b'.repeat(22);

test.describe('without scripts', () => {
  test.use({ javaScriptEnabled: false });

  test('a README reader follows the badge to the listings behind it', async ({ page }) => {
    await page.goto('/listed/' + badgeId);
    await expect(page.getByRole('heading', { name: 'Where Pg Bridge is listed' })).toBeVisible();
    await expect(page.getByText('Query PostgreSQL from any MCP client.')).toBeVisible();
    await expect(page.getByText('Listed on 1 site.')).toBeVisible();
    const row = page.getByRole('table', { name: 'Listings' }).getByRole('row').nth(1);
    await expect(row.getByRole('cell').first()).toHaveText('Awesome Example');
    await expect(row.getByRole('link')).toHaveAttribute('href', 'https://github.com/example-org/awesome-example/pull/7');
  });
});

test('the badge image is served to anyone and kept for an hour', async ({ request }) => {
  const image = await request.get('/listed/' + badgeId + '/badge.svg');
  expect(image.status()).toBe(200);
  expect(image.headers()['content-type']).toBe('image/svg+xml; charset=utf-8');
  expect(image.headers()['cache-control']).toBe('public, max-age=3600');
  expect(await image.text()).toContain('<title>Listed on 1 site</title>');
});

test('a badge that was turned off or never existed answers not found', async ({ page, request }) => {
  const stopped = '/listed/plb_' + 'z'.repeat(22);
  const answer = await page.goto(stopped);
  expect(answer?.status()).toBe(404);
  await expect(page.getByRole('heading', { name: 'This badge is off' })).toBeVisible();
  for (const address of [stopped + '/badge.svg', '/listed/anything/badge.svg']) {
    expect((await request.get(address)).status(), address).toBe(404);
  }
});
