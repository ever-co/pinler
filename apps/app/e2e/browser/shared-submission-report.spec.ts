// SPDX-License-Identifier: Apache-2.0
// Waits for spec 029.
import { expect, test } from '../frame/index.ts';

const projectId = '7b0c1f3e-2d4a-4c6b-9e8f-1a2b3c4d5e6f';
const token = 'pssr_' + 'a'.repeat(43);

test('a shared report opens from its link without a session and keeps the token out of every address', async ({ page }) => {
  const requested: string[] = [];
  page.on('request', request => requested.push(request.url()));
  await page.goto('/shared/submissions/' + projectId + '#' + token);
  await expect(page.getByRole('heading', { name: 'Pg Bridge submissions report' })).toBeVisible();
  await expect(page.getByText('Query PostgreSQL from any MCP client.')).toBeVisible();
  await expect(page.getByRole('table', { name: 'Submissions' }).getByRole('row')).toHaveCount(3);
  await expect(page.getByRole('region', { name: 'Product site' })).toContainText('18 more referring domains than before.');
  await expect(page.getByText(/This link works until/)).toBeVisible();
  await expect(page.getByRole('link', { name: 'Back to Submissions' })).toHaveCount(0);
  expect(requested.some(url => url.includes('pssr_'))).toBe(false);
});

test('an incomplete or stale link says what to do', async ({ page }) => {
  await page.goto('/shared/submissions/' + projectId);
  await expect(page.getByRole('main').getByRole('alert')).toHaveText('Open the complete link the report\'s owner sent you.');
  await page.goto('/shared/submissions/' + projectId + '#pssr_' + 'z'.repeat(43));
  await expect(page.getByText('This shared report is unavailable. Ask its owner for a fresh link.')).toBeVisible();
});
