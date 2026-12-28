// SPDX-License-Identifier: Apache-2.0
// Waits for spec 025.
import { expect, test } from '../frame/index.ts';
import { startDemoHost } from '../frame/hosts.ts';

test.use({ trace: 'off', screenshot: 'off', video: 'off' });

test('a visitor opens a seeded demo workspace with one click and switches roles', async ({ page }) => {
  test.setTimeout(120_000);
  const { origin, close } = await startDemoHost();
  try {
    await page.goto(origin + '/');
    await expect(page.getByRole('heading', { name: 'Open the demo' })).toBeVisible();
    await expect(page.getByRole('button', { name: /^(Marketing lead|Agency strategist|Founder)/ })).toHaveCount(3);

    const unknown = await page.request.post(origin + '/api/demo-session', {
      data: { role: 'administrator' },
      headers: { origin }
    });
    expect(unknown.status()).toBe(400);

    await page.getByRole('button', { name: /^Marketing lead/ }).click();
    const notice = page.getByRole('region', { name: 'Demo workspace' });
    await expect(notice).toContainText('You are the Marketing lead.');
    await expect(page.getByRole('link', { name: 'Trailhead Gear' })).toBeVisible();
    await expect(notice.getByRole('link', { name: 'Create your workspace' })).toHaveAttribute('href', /^https:\/\//);

    await notice.getByRole('button', { name: 'Switch role' }).click();
    await page.getByRole('button', { name: /^Founder/ }).click();
    await expect(page.getByRole('region', { name: 'Demo workspace' })).toContainText('You are the Founder.');
    await expect(page.getByRole('link', { name: 'Tidepool' })).toBeVisible();
  } finally {
    close();
  }
});
