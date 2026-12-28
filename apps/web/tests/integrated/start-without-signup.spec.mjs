import { expect, test } from '@playwright/test';
import { startAccountHost } from '../fixtures/account-host.mjs';

test('a visitor starts from a request without an account and keeps the project after signing up with Ever ID', async ({
  page
}) => {
  test.setTimeout(95_000);
  // Production offers Ever ID only until a mail sender exists, so Sign up opens the Ever ID registration form.
  const { origin, issuer, close } = await startAccountHost({ magicLink: false, emailPassword: false });
  try {
    let registration = null;
    await page.route(issuer.origin + '/authorize*', async (route) => {
      registration = new URL(route.request().url()).searchParams.get('prompt');
      const callback = issuer.authorize(route.request().url(), origin, 'visitor-signs-up', 'visitor@example.test');
      await route.fulfill({ status: 302, headers: { location: origin + callback } });
    });
    const request = 'How is example.com cited in AI answers about project tracking?';
    const start = await page.goto(origin + '/start#prompt=' + encodeURIComponent(request));
    expect(start.headers()['x-frame-options']).toBe('DENY');
    expect(start.headers()['content-security-policy']).toContain("frame-ancestors 'none'");
    await expect(page).toHaveURL(/\/projects\/[0-9a-f-]+\/si$/, { timeout: 30_000 });

    const panel = page.getByRole('complementary', { name: 'Ever SI' });
    await expect(panel.locator('.turn-question')).toHaveText(request);
    await expect(panel.locator('.turn-answer')).toContainText('A site audit and a saved AI answer run now at no cost.');
    await expect(panel.getByRole('heading', { name: 'Ever SI', exact: true }).first()).toBeVisible();
    const banner = page.getByRole('region', { name: 'Account' });
    await expect(banner).toContainText('You’re working without an account.');
    await expect(banner).toContainText('kept for 7 more days');
    await expect(page.getByRole('button', { name: 'Disconnect', exact: true })).toHaveCount(0);

    // The workspace model is a setting of the operator, so a visitor is never sent to ask for one.
    const assistantState = page.waitForResponse((response) => response.url().includes('/api/assistant/'));
    await page.reload();
    await assistantState;
    await expect(banner).toBeVisible();
    await expect(panel.getByText(/No workspace model configured|Set up a workspace model/)).toHaveCount(0);
    const refused = await page.request.patch(origin + '/api/research/providers/searchapi/settings', {
      headers: { origin },
      data: { credentials: { apiKey: 'visitor-key' } }
    });
    expect(refused.status()).toBe(403);
    expect((await refused.json()).message).toBe('Sign up to connect a provider.');

    await page.goto(origin + '/start#prompt=' + encodeURIComponent('Now check example.com again'));
    await expect(page).toHaveURL(/\/projects\/[0-9a-f-]+\/si$/);
    const projects = await (await page.request.get(origin + '/api/research/projects')).json();
    expect(projects.map((project) => project.domain)).toEqual(['example.com']);

    await banner.getByRole('link', { name: 'Sign up' }).click();
    await expect(page.getByRole('button', { name: 'Disconnect', exact: true })).toBeVisible();
    expect(registration).toBe('create');
    await expect(page.getByRole('region', { name: 'Account' })).toHaveCount(0);
    const kept = await (await page.request.get(origin + '/api/research/projects')).json();
    expect(kept.map((project) => project.id)).toEqual(projects.map((project) => project.id));

    // A link opened in a signed-in browser never adds a project by itself.
    const linked = 'Audit linked.example for pages that cannot be indexed.';
    await page.goto(origin + '/start#prompt=' + encodeURIComponent(linked));
    await expect(page).toHaveURL(/\/projects\/new$/);
    await expect(page.getByText('Your request: ' + linked)).toBeVisible();
    await expect(page.getByLabel('Site domain')).toHaveValue('linked.example');
    const notice = await page.locator('.form-panel > .notice').boundingBox();
    const firstField = await page.locator('label', { hasText: 'Project name' }).boundingBox();
    expect(firstField.y - (notice.y + notice.height)).toBeGreaterThanOrEqual(16);
    const unchanged = await (await page.request.get(origin + '/api/research/projects')).json();
    expect(unchanged.map((project) => project.domain)).toEqual(['example.com']);
  } finally {
    await close();
  }
});
