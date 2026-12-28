// SPDX-License-Identifier: Apache-2.0
import { expect, expectSignedIn, expectVisitor, test } from '../frame/index.ts';
import { startAccountHost } from '../frame/hosts.ts';

/** The addresses at which the page offered to create a project, for however short a time. */
async function watchForOffers(page) {
  const offers = [];
  await page.exposeFunction('noteOffer', (address) => void offers.push(address));
  await page.addInitScript(() => {
    const look = () => {
      if (document.body?.innerText.includes('Create project')) globalThis.noteOffer(location.pathname);
    };
    new MutationObserver(look).observe(document, { childList: true, subtree: true, characterData: true });
  });
  return offers;
}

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

    // This server has no model for a new workspace, so Pinler answers the request itself and says where to start.
    const panel = page.getByRole('complementary', { name: 'Ever SI', exact: true });
    const field = panel.getByRole('textbox', { name: 'Research question' });
    await expect(panel.locator('[data-author="person"]')).toContainText(request);
    await expect(panel.locator('[data-author="assistant"]')).toContainText('Everything you do here moves into it when you sign up.');
    await expect(field).toHaveValue('');
    const banner = page.getByRole('region', { name: 'Account' });
    await expect(banner).toContainText('You’re working without an account.');
    await expect(banner).toContainText('kept for 7 more days');
    await expectVisitor(page);

    await page.reload();
    await expect(banner).toBeVisible();
    const refused = await page.request.patch(origin + '/api/v1/providers/searchapi/settings', {
      headers: { origin },
      data: { credentials: { apiKey: 'visitor-key' } }
    });
    expect(refused.status()).toBe(403);
    expect((await refused.json()).message).toBe('Sign up to connect a provider.');

    const again = 'Now check example.com again';
    await page.goto(origin + '/start#prompt=' + encodeURIComponent(again));
    await expect(page).toHaveURL(/\/projects\/[0-9a-f-]+\/si$/);
    // The workspace was there before, so this one waits until the visitor sends it.
    await expect(field).toHaveValue(again);
    const projects = await (await page.request.get(origin + '/api/v1/projects')).json();
    expect(projects.map((project) => project.domain)).toEqual(['example.com']);

    // From here on the page never offers a new project in place of the one that is on its way.
    const offers = await watchForOffers(page);
    await banner.getByRole('link', { name: 'Sign up' }).click();
    await expectSignedIn(page);
    expect(registration).toBe('create');
    await expect(page.getByRole('region', { name: 'Account' })).toHaveCount(0);
    // The server moves the work into the account in the background, and the page opens it once it is there.
    await page.goto(origin + '/');
    await expect(page.getByLabel('Project', { exact: true })).toHaveValue(projects[0].id, { timeout: 20_000 });
    await expect(page.locator('main header')).toContainText('example.com');
    const kept = await (await page.request.get(origin + '/api/v1/projects')).json();
    expect(kept.map((project) => project.id)).toEqual(projects.map((project) => project.id));
    expect(offers).toEqual([]);

    // A link opened in a signed-in browser never adds a project by itself.
    const linked = 'Audit linked.example for pages that cannot be indexed.';
    await page.goto(origin + '/start#prompt=' + encodeURIComponent(linked));
    await expect(page).toHaveURL(/\/projects\/new$/);
    await expect(page.getByText('Your request: ' + linked)).toBeVisible();
    await expect(page.getByLabel('Site domain')).toHaveValue('linked.example');
    const notice = await page.locator('.form-panel > .notice').boundingBox();
    const firstField = await page.locator('label', { hasText: 'Project name' }).boundingBox();
    expect(firstField.y - (notice.y + notice.height)).toBeGreaterThanOrEqual(16);
    const unchanged = await (await page.request.get(origin + '/api/v1/projects')).json();
    expect(unchanged.map((project) => project.domain)).toEqual(['example.com']);
  } finally {
    await close();
  }
});
