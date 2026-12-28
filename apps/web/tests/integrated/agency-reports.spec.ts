import { test, expect, type Page } from '@playwright/test';

async function project(page: Page, key: string, name: string, domain: string) {
  await page.goto('/');
  await page.getByLabel('Workspace access key').fill(key);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByLabel('Project name').fill(name);
  await page.getByLabel('Site domain').fill(domain);
  await page.getByRole('button', { name: 'Create project' }).click();
  await expect(page.getByRole('heading', { name: 'No research runs yet' })).toBeVisible();
  const id = new URL(page.url()).pathname.split('/')[2];
  await page.getByRole('navigation').getByRole('link', { name: 'Reports', exact: true }).click();
  await page.getByRole('link', { name: 'Agency reports and sharing' }).click();
  return id;
}

test('two independent project owners authorize a restricted export and revoke the anonymous reader', async ({
  page,
  browser,
}) => {
  test.setTimeout(90000);
  const baseURL = test.info().project.use.baseURL;
  const clientContext = await browser.newContext({ baseURL });
  const guestContext = await browser.newContext({ baseURL });
  try {
    const client = await clientContext.newPage(),
      guest = await guestContext.newPage();
    await project(page, process.env.PINLER_BROWSER_AGENCY_KEY!, 'Agency office', 'agency.example');
    const clientId = await project(
      client,
      process.env.PINLER_BROWSER_AGENCY_CLIENT_KEY!,
      'Private account',
      'client.example',
    );
    const runs = '/api/research/projects/' + clientId + '/runs';
    const capture = await client.request.post(runs, {
      headers: { Origin: new URL(client.url()).origin },
      data: {
        providerId: 'answer-evidence',
        capability: 'answers',
        input: {
          prompt: 'Private buyer question',
          answer: 'Private capture',
          engine: 'Recorded surface',
          comparisonDomains: 'rival.example',
          citations: ['https://rival.example/private'],
        },
      },
    });
    expect(capture.status()).toBe(202);
    const { id } = await capture.json();
    await expect
      .poll(async () => (await (await client.request.get(runs + '/' + id)).json()).status)
      .toBe('completed');
    await page.getByLabel('Public report title').fill('Quarterly visibility');
    await page.getByRole('button', { name: 'Create agency report' }).click();
    await page.getByRole('button', { name: 'Create invitation' }).click();
    const invite = await page.getByLabel('Invitation code', { exact: true }).inputValue();
    await client.getByLabel('Source invitation code').fill(invite);
    await client.getByRole('button', { name: 'Review invitation' }).click();
    await expect(client.getByText('Managing project · agency.example')).toBeVisible();
    await client.getByLabel('Shared project label').fill('North region');
    await client.getByRole('checkbox', { name: /I approve sharing/ }).check();
    await client.getByRole('button', { name: 'Approve project coverage' }).click();
    await expect(client.getByRole('button', { name: 'Withdraw approval for North region' })).toBeVisible();
    await page.getByRole('button', { name: 'Refresh approved sources' }).click();
    await page.getByRole('checkbox', { name: 'North region' }).check();
    await page.getByRole('button', { name: 'Issue shared link' }).click();
    const share = await page.getByLabel('Shared link', { exact: true }).inputValue();
    const requested: string[] = [];
    guest.on('request', (req) => requested.push(req.url()));
    await guest.goto(share);
    await expect(guest.getByRole('heading', { name: 'Quarterly visibility' })).toBeVisible();
    await expect(guest.getByText('North region', { exact: true })).toBeVisible();
    expect(requested.some((url) => url.includes('pshr_'))).toBe(false);
    const pending = guest.waitForEvent('download');
    await guest.getByRole('button', { name: 'Download approved counts' }).click();
    const stream = await (await pending).createReadStream(),
      chunks = [];
    for await (const chunk of stream!) chunks.push(chunk);
    const exportData = JSON.parse(Buffer.concat(chunks).toString());
    expect(exportData.totalSources).toBe(1);
    expect(exportData.coverage['competing-no-owned']).toBe(1);
    expect(Object.keys(exportData.sources[0]).sort()).toEqual(['coverage', 'label']);
    expect(JSON.stringify(exportData)).not.toContain('Private');
    await guest.setViewportSize({ width: 390, height: 844 });
    expect(await guest.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
    await guest.screenshot({ path: test.info().outputPath('shared-counts-mobile.png'), fullPage: true });
    await client.getByRole('button', { name: 'Withdraw approval for North region' }).click();
    await expect(client.getByText('This project has no active agency approvals.')).toBeVisible();
    await guest.getByRole('button', { name: 'Refresh coverage' }).click();
    await expect(guest.getByText(/0 approved sources/)).toBeVisible();
    await expect(guest.getByText('North region')).toHaveCount(0);
    await page.getByRole('button', { name: 'Revoke shared link' }).click();
    await expect(page.getByRole('button', { name: 'Revoke shared link' })).toHaveCount(0);
    await guest.getByRole('button', { name: 'Download approved counts' }).click();
    await expect(guest.getByRole('alert').filter({hasText:'shared report is unavailable'})).toBeVisible();
    await expect(guest.getByRole('button', { name: 'Download approved counts' })).toHaveCount(0);
  } finally {
    await clientContext.close();
    await guestContext.close();
  }
});
