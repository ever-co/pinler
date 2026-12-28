// SPDX-License-Identifier: Apache-2.0
import { expect, test } from './browser.ts';
import { openFootMenu } from './menu.ts';

const addresses = ['/', '/projects/harbor-cafe/alerts', '/projects/new'];

test('a build without projects asks for none and shows no alert', async ({ page, openAs }) => {
  const asked: string[] = [];
  page.on('request', (request) => {
    if (request.url().includes('/api/v1/projects')) asked.push(request.url());
  });
  for (const address of addresses) {
    await openAs('no-projects', address);
    await expect(page.getByRole('heading', { level: 3, name: 'This installation has no projects' }), address).toBeVisible();
    await expect(page.getByText('Pages of a project open once whoever runs it adds the projects module.')).toBeVisible();
    await expect(page.getByLabel('Project', { exact: true })).toHaveCount(0);
    await expect(page.getByRole('link', { name: 'New project' })).toHaveCount(0);
    await expect(page.getByRole('main').getByRole('alert')).toHaveCount(0);
    await expect(page.getByText('Loading projects…')).toHaveCount(0);
  }
  expect(asked).toEqual([]);
  await (await openFootMenu(page)).getByRole('link', { name: 'Settings' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Settings');
});

test('a workspace that switched projects off says who can switch them on', async ({ page, openAs }) => {
  await openAs('projects-off', '/projects/harbor-cafe/overview');
  await expect(page.getByRole('heading', { level: 3, name: 'Projects are switched off' })).toBeVisible();
  await expect(page.getByText('An owner of the workspace can switch its module on in Settings.')).toBeVisible();
  await expect(page.getByLabel('Project', { exact: true })).toHaveCount(0);
  await expect(page.getByRole('main').getByRole('alert')).toHaveCount(0);
});
