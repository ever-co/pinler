// SPDX-License-Identifier: Apache-2.0
// Waits for spec 031.
import { addresses, keys, expect, test } from '../frame/index.ts';

test('reads a YouTube video and plans an article from it', async ({ page }) => {
  test.setTimeout(90_000);
  const token = keys.second;
  const headers = { authorization: 'Bearer ' + token };
  const api = `${addresses.api}/v1/projects`;
  const created = await page.request.post(api, { headers, data: { name: 'Slotwise', domain: 'slotwise.example.com' } });
  expect(created.ok()).toBe(true);
  const project = (await created.json()).id;

  await page.goto('/projects/' + project + '/content');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const panel = page.locator('section.panel', { has: page.getByRole('heading', { name: 'From a video', exact: true }) });
  await panel.getByLabel('YouTube video address').fill('https://youtu.be/dQw4w9WgXcQ');
  await panel.getByRole('button', { name: 'Read the video' }).click();
  const video = panel.getByRole('list', { name: 'Video read' }).getByRole('listitem');
  await expect(video.getByRole('heading', { name: 'How salons stopped no-shows' })).toBeVisible();
  await expect(video.getByText('Salon Owners Club · 27 words read.')).toBeVisible();
  await expect(video.getByRole('link', { name: 'Watch the video' }))
    .toHaveAttribute('href', 'https://www.youtube.com/watch?v=dQw4w9WgXcQ');
  await video.getByRole('button', { name: 'Plan an article' }).click();
  await expect(video.getByText('Already in the writing queue.')).toBeVisible();
  await expect(video.getByRole('button')).toHaveCount(0);

  const queue = page.locator('section.panel', { has: page.getByRole('heading', { name: 'Writing queue', exact: true }) });
  const queued = queue.getByRole('listitem').filter({ hasText: 'How salons stopped no-shows' });
  await expect(queued.getByText('Written from a video by Salon Owners Club.')).toBeVisible();
  await expect(queued.getByRole('link', { name: 'Watch the video' }))
    .toHaveAttribute('href', 'https://www.youtube.com/watch?v=dQw4w9WgXcQ');
});
