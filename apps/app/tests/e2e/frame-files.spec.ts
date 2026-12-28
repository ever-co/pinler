// SPDX-License-Identifier: Apache-2.0
import { expect, test } from './either-app.ts';
import { openFootMenu } from './menu.ts';

test('the mark and the name of the product are served as drawings', async ({ page, open }) => {
  await open('/projects/harbor-cafe/alerts');
  for (const address of ['/icon.svg', '/brand/pinler.svg']) {
    const answer = await page.request.get(address);
    expect(answer.status()).toBe(200);
    expect(answer.headers()['content-type']).toContain('image/svg+xml');
    expect(await answer.text()).toContain('<svg');
  }
  await expect(page.getByRole('link', { name: 'Ever Pinler' })).toHaveAttribute('href', '/');
});

test('the source is offered exactly when the build has it', async ({ page, open }) => {
  await open('/projects/harbor-cafe/alerts');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Alerts');
  const answer = await page.request.get('/source/ever-pinler-source.tar.gz');
  const offer = (await openFootMenu(page)).getByRole('link', { name: 'Download source code' });
  await expect(offer).toHaveCount(answer.ok() ? 1 : 0);
});
