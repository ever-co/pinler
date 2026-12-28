// SPDX-License-Identifier: Apache-2.0
// Waits for spec 025.
import { expect, test } from '../frame/index.ts';
import { startAccountHost } from '../frame/hosts.ts';

test.use({ trace: 'off', screenshot: 'off', video: 'off' });

test('an owner invites a viewer who joins by link, reads the shared workspace and is removed', async ({ page, browser }) => {
  test.setTimeout(150_000);
  const { origin, issuer, close } = await startAccountHost();
  const teammateContext = await browser.newContext();
  const teammate = await teammateContext.newPage();
  async function everId(target, subject, email) {
    await target.route(issuer.origin + '/authorize*', async (route) => {
      const callback = issuer.authorize(route.request().url(), origin, subject, email);
      await route.fulfill({ status: 302, headers: { location: origin + callback } });
    });
  }
  try {
    await everId(page, 'team-owner', 'owner@example.com');
    await page.goto(origin);
    await page.getByRole('button', { name: 'Sign in with Ever ID' }).click();
    await page.getByLabel('Project name').fill('Shared site');
    await page.getByLabel('Site domain').fill('shared.example.com');
    await page.getByRole('button', { name: 'Create project' }).click();
    await expect(page.getByRole('link', { name: 'Shared site', exact: true })).toBeVisible();
    await expect(page.getByLabel('Workspace', { exact: true })).toHaveCount(0);

    await page.getByRole('link', { name: 'Team', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Invite someone' })).toBeVisible();
    await expect(page.getByText('You haven’t invited anyone yet.')).toBeVisible();
    await page.getByRole('combobox', { name: 'Role', exact: true }).selectOption('viewer');
    await expect(page.getByText('Reads projects, research and content. Changes nothing.')).toBeVisible();
    await page.getByRole('button', { name: 'Create invitation link' }).click();
    const link = await page.getByLabel('Invitation link').inputValue();
    const address = new URL(link);
    expect(address.origin + address.pathname).toBe(origin + '/join');
    expect(address.search).toBe('');
    expect(address.hash.length).toBe(44);
    await page.getByRole('button', { name: 'Done', exact: true }).click();
    await expect(page.getByText('Waiting', { exact: true })).toBeVisible();

    await everId(teammate, 'team-viewer', 'viewer@example.com');
    const joinRequests = [];
    teammate.on('request', (request) => joinRequests.push(request.url()));
    await teammate.goto(link);
    await teammate.getByRole('button', { name: 'Sign in with Ever ID' }).click();
    await expect(teammate.getByRole('heading', { name: /invited you$/ })).toBeVisible();
    expect(new URL(teammate.url()).hash).toBe('');
    expect(joinRequests.some((url) => url.includes(address.hash.slice(1)))).toBe(false);
    await expect(teammate.getByText(/as viewer\./)).toBeVisible();
    await teammate.getByRole('button', { name: 'Join workspace' }).click();

    const switcher = teammate.getByLabel('Workspace', { exact: true });
    await expect(switcher).toBeVisible();
    await expect(teammate.getByText('You can read this workspace but not change it.')).toBeVisible();
    await expect(teammate.getByRole('link', { name: 'Shared site', exact: true })).toBeVisible();
    expect(await teammate.evaluate(() => localStorage.getItem('pinler.invitation'))).toBeNull();
    const refused = await teammate.request.post(origin + '/api/research/projects', {
      headers: { origin },
      data: { name: 'Unwanted', domain: 'unwanted.example.com' }
    });
    expect(refused.status()).toBe(403);
    expect((await refused.json()).message).toBe('Viewers can read this workspace but not change it.');
    await switcher.selectOption({ label: 'Your workspace' });
    await expect(teammate.getByLabel('Project name')).toBeVisible();
    await expect(teammate.getByText('You can read this workspace but not change it.')).toHaveCount(0);

    await page.reload();
    await expect(page.getByText('viewer@example.com')).toBeVisible();
    await expect(page.getByText('Used', { exact: true })).toHaveCount(2);
    await page.getByRole('combobox', { name: /^Role of / }).selectOption('editor');
    await expect(page.getByText(/is now editor\.$/)).toBeVisible();
    await page.getByRole('button', { name: /^Remove / }).click();
    await page.getByRole('button', { name: 'Confirm: remove' }).click();
    await expect(page.getByText(/no longer has access\.$/)).toBeVisible();
    await expect(page.getByText('viewer@example.com')).toHaveCount(0);

    await teammate.goto(origin);
    await expect(teammate.getByLabel('Workspace', { exact: true })).toHaveCount(0);
    await expect(teammate.getByLabel('Project name')).toBeVisible();
  } finally {
    await teammateContext.close();
    await close();
  }
});
