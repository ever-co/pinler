// SPDX-License-Identifier: Apache-2.0
// Waits for spec 025.
import { expect, test } from '../frame/index.ts';
import { startAccountHost } from '../frame/hosts.ts';

test.use({ trace: 'off', screenshot: 'off', video: 'off' });

test('issues and revokes scoped machine credentials from a signed-in account', async ({
  page,
  browser
}) => {
  test.setTimeout(100_000);
  const { origin, api, issuer, close } = await startAccountHost();
  const field = page.getByLabel('New integration key', { exact: true });
  async function apiCall(key, path, body) {
    return fetch(api + '/v1/' + path, {
      method: body === undefined ? 'GET' : 'POST',
      headers: {
        authorization: 'Bearer ' + key,
        'content-type': 'application/json'
      },
      body: body === undefined ? undefined : JSON.stringify(body)
    });
  }
  async function issue(name, scope, days) {
    await page.getByLabel('Key name').fill(name);
    await page.getByRole('combobox', { name: 'Access', exact: true }).selectOption(scope);
    await page.getByLabel('Expires in days').fill(String(days));
    const creation = page.waitForResponse(
      (response) =>
        response.url() === origin + '/api/auth/create-integration-key' &&
        response.request().method() === 'POST'
    );
    await page.getByRole('button', { name: 'Create key', exact: true }).click();
    expect((await (await creation).headerValue('cache-control'))?.includes('no-store')).toBe(true);
    await expect(page.getByRole('heading', { name: 'Save your new key' })).toBeVisible();
    const value = await field.inputValue();
    expect(value.length >= 32).toBe(true);
    await expect(field).toHaveAttribute('type', 'password');
    await page.getByRole('button', { name: 'Show key', exact: true }).click();
    await expect(field).toHaveAttribute('type', 'text');
    await page.getByRole('button', { name: 'Hide key', exact: true }).click();
    await page.getByRole('button', { name: 'Copy key' }).click();
    await expect(page.getByText('Key copied.', { exact: true })).toBeVisible();
    expect(await page.evaluate(() => globalThis.__integrationKeyCopied)).toBe(true);
    const persisted = await field.evaluate((input) =>
      [window.location.href, ...Object.values(localStorage), ...Object.values(sessionStorage)].some(
        (text) => text.includes(input.value)
      )
    );
    expect(persisted).toBe(false);
    if (scope === 'read') {
      await page.getByRole('button', { name: 'Done', exact: true }).click();
    } else {
      await page.getByRole('link', { name: 'Sign-in methods' }).click();
      await expect(page.getByRole('heading', { name: 'Connected methods' })).toBeVisible();
      await page.getByRole('link', { name: 'Integration keys' }).click();
      await expect(page.getByRole('heading', { name: 'Issued keys' })).toBeVisible();
    }
    await expect(field).toHaveCount(0);
    return value;
  }
  try {
    // Observe the browser clipboard request without writing a generated test credential to the OS clipboard.
    await page.addInitScript(() =>
      Object.defineProperty(navigator, 'clipboard', {
        configurable: true,
        value: {
          writeText: async (text) => {
            globalThis.__integrationKeyCopied = [...document.querySelectorAll('input[readonly]')].some(
              (input) => input.value === text
            );
          }
        }
      })
    );
    await page.route(issuer.origin + '/authorize*', async (route) => {
      const callback = issuer.authorize(route.request().url(), origin, 'key-owner', 'keys@example.test');
      await route.fulfill({ status: 302, headers: { location: origin + callback } });
    });
    await page.goto(origin);
    await page.getByRole('button', { name: 'Sign in with Ever ID' }).click();
    await page.getByLabel('Project name').fill('Integration evidence');
    await page.getByLabel('Site domain').fill('example.test');
    await page.getByRole('button', { name: 'Create project' }).click();
    await expect(page.getByRole('link', { name: 'Integration evidence', exact: true })).toBeVisible();
    const projects = await (await page.request.get(origin + '/api/research/projects')).json();
    const project = projects[0].id;
    await page.getByRole('link', { name: 'Integration keys' }).click();
    await expect(page.getByRole('heading', { name: 'Integration keys' })).toBeVisible();
    await expect(page.getByLabel('Expires in days')).toHaveValue('90');
    await expect(page.getByRole('combobox', { name: 'Access', exact: true })).toHaveValue('read');
    await page.getByLabel('Expires in days').fill('366');
    expect(
      await page.getByLabel('Expires in days').evaluate((input) => input.validity.rangeOverflow)
    ).toBe(true);
    await page.getByLabel('Expires in days').fill('90');
    await test.step('asks the account holder to sign in again for a stale session', async () => {
      await page.route(
        '**/api/auth/create-integration-key',
        (route) => route.fulfill({ status: 403, json: { code: 'SESSION_NOT_FRESH' } }),
        { times: 1 }
      );
      await page.getByLabel('Key name').fill('Requires recent sign-in');
      await page.getByRole('button', { name: 'Create key', exact: true }).click();
      await expect(page.getByRole('button', { name: 'Sign out to continue' })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Create key', exact: true })).toBeDisabled();
      await page.reload();
    });
    const read = await issue('Reporting reader', 'read', 1);
    const write = await issue('Research integration', 'research', 7);
    const methods = await page.request.get(origin + '/api/auth/integration-keys');
    expect(methods.status()).toBe(200);
    const records = await methods.json();
    expect(records.length).toBe(2);
    for (const record of records) {
      expect(Object.keys(record).sort()).toEqual([
        'createdAt',
        'expiresAt',
        'id',
        'name',
        'revokedAt',
        'scope'
      ]);
      const ttl = (Date.parse(record.expiresAt) - Date.parse(record.createdAt)) / 86400000;
      expect(Math.round(ttl)).toBe(record.scope === 'read' ? 1 : 7);
    }
    const listed = await apiCall(read, 'projects');
    expect(listed.status).toBe(200);
    expect((await listed.json()).map((p) => p.id)).toEqual([project]);
    const draft = {
      providerId: 'page-audit',
      capability: 'audit',
      input: {
        url: 'https://example.test/',
        html: '<title>Integration research</title><h1>Evidence</h1>'
      }
    };
    const base = 'projects/' + project;
    expect((await apiCall(read, base + '/runs', draft)).status).toBe(403);
    const submitted = await apiCall(write, base + '/runs', draft);
    expect(submitted.status).toBe(202);
    const run = await submitted.json();
    await expect
      .poll(async () => (await (await apiCall(read, base + '/runs/' + run.id)).json()).status)
      .toBe('completed');
    expect((await apiCall(read, base + '/briefs', { runId: run.id })).status).toBe(403);
    expect((await apiCall(write, base + '/briefs', { runId: run.id })).ok).toBe(true);

    const guest = await browser.newContext();
    try {
      const machine = await guest.newPage();
      await machine.goto(origin + '/account/integration-keys');
      await machine.getByRole('button', { name: 'Use a workspace access key' }).click();
      await machine.getByLabel('Workspace access key').fill(read);
      await machine.getByRole('button', { name: 'Connect', exact: true }).click();
      await expect(machine).toHaveURL(origin + '/');
      await expect(machine.getByRole('link', { name: 'Integration keys' })).toHaveCount(0);
      expect((await machine.request.get(origin + '/api/auth/integration-keys')).status()).toBe(401);
    } finally {
      await guest.close();
    }

    await page.getByRole('button', { name: 'Revoke Reporting reader' }).click();
    await page.getByRole('button', { name: 'Cancel', exact: true }).click();
    expect((await apiCall(read, 'projects')).status).toBe(200);
    await page.getByRole('button', { name: 'Revoke Reporting reader' }).click();
    await page.getByRole('button', { name: 'Confirm revocation' }).click();
    await expect(page.getByText('Reporting reader revoked.', { exact: true })).toBeVisible();
    expect((await apiCall(read, 'projects')).status).toBe(401);
    expect((await apiCall(write, 'projects')).status).toBe(200);
    await page.reload();
    await expect(page.getByRole('heading', { name: 'Reporting reader' })).toBeVisible();
    await expect(field).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Revoke Reporting reader' })).toHaveCount(0);
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.emulateMedia({ colorScheme: 'light' });
    await page.screenshot({ path: test.info().outputPath('keys-desktop.png'), fullPage: true });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.emulateMedia({ colorScheme: 'dark' });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
    await page.screenshot({ path: test.info().outputPath('keys-mobile.png'), fullPage: true });
  } finally {
    await page.close();
    await close();
  }
});
