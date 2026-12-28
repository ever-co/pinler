// SPDX-License-Identifier: Apache-2.0
// Waits for spec 031.
import { addresses, keys, expect, test } from '../frame/index.ts';

test('finds news stories and plans an article about one', async ({ page }) => {
  test.setTimeout(90_000);
  const token = keys.second;
  const headers = { authorization: 'Bearer ' + token };
  const api = `${addresses.api}/v1/projects`;
  const created = await page.request.post(api, { headers, data: { name: 'Slotwise', domain: 'slotwise.example.com' } });
  expect(created.ok()).toBe(true);
  const project = (await created.json()).id;
  const settings = await page.request.put(api + '/' + project + '/content/settings',
    { headers, data: { cover: ['salon no-shows'], excludedCompetitors: ['Acme Salons'] } });
  expect(settings.ok()).toBe(true);

  await page.goto('/projects/' + project + '/content');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const news = page.locator('section.panel', { has: page.getByRole('heading', { name: 'News stories', exact: true }) });
  await expect(news.getByLabel('Words to search the news for')).toHaveAttribute('placeholder', 'salon no-shows');
  await news.getByRole('button', { name: 'Find news' }).click();
  const stories = news.getByRole('list', { name: 'News stories found' }).getByRole('listitem');
  await expect(stories).toHaveCount(3);

  const excluded = stories.filter({ hasText: 'Acme Salons opens its hundredth shop' });
  await expect(excluded.getByText('From or about Acme Salons, which the content settings exclude.')).toBeVisible();
  await expect(excluded.getByRole('button')).toHaveCount(0);
  const deposits = stories.filter({ hasText: 'Salons add deposits as no-shows climb' });
  await expect(deposits.getByText('Example News · Dec 7, 2026.')).toBeVisible();
  await expect(deposits.getByRole('link', { name: 'Read the story' }))
    .toHaveAttribute('href', 'https://news.example.com/salons-deposits');
  await deposits.getByRole('button', { name: 'Plan an article' }).click();
  await expect(deposits.getByText('Already in the writing queue.')).toBeVisible();
  await expect(deposits.getByRole('button')).toHaveCount(0);

  const queue = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Writing queue', exact: true }) });
  const queued = queue.getByRole('listitem').filter({ hasText: 'Salons add deposits as no-shows climb' });
  await expect(queued.getByText('Reports on a story from Example News.')).toBeVisible();
  await expect(queued.getByRole('link', { name: 'Read the story' }))
    .toHaveAttribute('href', 'https://news.example.com/salons-deposits');
});
