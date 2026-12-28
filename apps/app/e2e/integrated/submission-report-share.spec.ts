// SPDX-License-Identifier: Apache-2.0
// Waits for spec 029.
import { addresses, keys, expect, test } from '../frame/index.ts';

test('a client reads the submissions report from a shared link until the owner stops it', async ({ page, browser }) => {
  test.setTimeout(90000);
  const token = keys.second;
  const headers = { authorization: 'Bearer ' + token };
  const api = `${addresses.api}/v1/projects`;
  const project = await page.request.post(api, { headers, data: { name: 'Listing desk', domain: 'listing.example' } });
  expect(project.ok()).toBe(true);
  const { id } = await project.json();
  const profile = await page.request.put(api + '/' + id + '/profile', {
    headers,
    data: {
      name: 'Query Bridge', kind: 'mcp-server', summary: 'Query a database from any MCP client.',
      description: 'An open-source MCP server that answers SQL questions.', websiteUrl: 'https://listing.example',
      pricing: 'open-source', openSource: true, categories: ['databases'],
    },
  });
  expect(profile.ok()).toBe(true);
  const ranked = await page.request.get(api + '/' + id + '/destination-recommendations?limit=1', { headers });
  const [first] = await ranked.json();
  const prepared = await page.request.post(api + '/' + id + '/submissions', {
    headers,
    data: { destinationId: first.destination.id },
  });
  expect(prepared.ok()).toBe(true);

  await page.goto('/projects/' + id + '/submissions');
  await page.getByLabel('Workspace access key').fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const share = page.getByRole('button', { name: 'Share report' });
  await share.click();
  await expect(share).toHaveAttribute('aria-expanded', 'true');
  await page.getByLabel('Link works for').selectOption('24');
  await page.getByRole('button', { name: 'Create link' }).click();
  const link = await page.getByLabel('Shared link').inputValue();
  expect(link).toMatch(new RegExp('/shared/submissions/' + id + '#pssr_[A-Za-z0-9_-]{43}$'));
  await expect(page.getByRole('button', { name: 'Create a new link' })).toBeVisible();

  const guestContext = await browser.newContext({ baseURL: test.info().project.use.baseURL });
  try {
    const guest = await guestContext.newPage();
    await guest.goto(link);
    await expect(guest.getByRole('heading', { name: 'Query Bridge submissions report' })).toBeVisible();
    await expect(guest.getByText('Query a database from any MCP client.')).toBeVisible();
    await expect(guest.getByRole('table', { name: 'Submissions' }).getByRole('row')).toHaveCount(2);
    await expect(guest.getByRole('cell', { name: first.destination.name })).toBeVisible();
    await expect(guest.getByRole('link', { name: 'Back to Submissions' })).toHaveCount(0);

    await page.getByRole('button', { name: 'Stop sharing' }).click();
    await expect(page.getByRole('button', { name: 'Create link' })).toBeVisible();
    await expect(page.getByLabel('Shared link')).toHaveCount(0);
    await guest.reload();
    await expect(guest.getByText('This shared report is unavailable. Ask its owner for a fresh link.')).toBeVisible();
  } finally {
    await guestContext.close();
  }
});
