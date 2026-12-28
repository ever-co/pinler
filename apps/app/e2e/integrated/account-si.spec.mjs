// SPDX-License-Identifier: Apache-2.0
// Waits for spec 024.
import { test, expect } from '../frame/index.ts';
import { once } from 'node:events';
import { createServer } from 'node:http';
import { startAccountHost } from '../frame/hosts.ts';

test('verified accounts use only their authorized workspace model after consent', async ({ browser }) => {
  test.setTimeout(100_000);
  const host = await startAccountHost();
  const contexts = [];
  const calls = [];
  const model = createServer(async (req, res) => {
    if (req.method !== 'POST' || req.url !== '/api/chat') return res.writeHead(404).end();
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const { model, messages } = JSON.parse(Buffer.concat(chunks));
    calls.push({ model, messages, credentialForwarded: !!(req.headers.authorization || req.headers.cookie) });
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ message: { content: JSON.stringify({ action: 'runs', term: '' }) } }));
  });
  const headers = { origin: host.origin };
  async function account(name) {
    const context = await browser.newContext();
    contexts.push(context);
    const page = await context.newPage();
    await page.route(host.issuer.origin + '/authorize*', async route => {
      const callback = host.issuer.authorize(route.request().url(), host.origin, name, name + '@example.test');
      await route.fulfill({ status: 302, headers: { location: host.origin + callback } });
    });
    await page.goto(host.origin);
    await page.getByRole('button', { name: 'Sign in with Ever ID' }).click();
    await expect(page.getByLabel('Project name')).toBeVisible();
    const created = await page.request.post(host.origin + '/api/research/projects', {
      headers, data: { name, domain: name + '.example.test' }
    });
    expect(created.ok()).toBe(true);
    const { id } = await created.json();
    const endpoint = host.origin + '/api/assistant/' + id;
    const status = await (await page.request.get(endpoint)).json();
    expect(status).toEqual({ modelConfigured: false, workspaceRef: expect.stringMatching(/^[a-f0-9]{64}$/) });
    await page.goto(host.origin + '/projects/' + id + '/si');
    const panel = page.getByRole('complementary', { name: 'Ever SI', exact: true });
    await expect(panel.getByText(/No workspace model configured/)).toBeVisible();
    return { page, panel, id, endpoint, ref: status.workspaceRef };
  }
  try {
    model.listen(0, '127.0.0.1');
    await once(model, 'listening');
    const profile = { origin: 'http://127.0.0.1:' + model.address().port, model: 'research-selector' };
    const owner = await account('researcher-one');
    const peer = await account('researcher-two');
    expect(owner.ref).not.toEqual(peer.ref);
    const operatorHeaders = { authorization: 'Bearer ' + host.operator };
    const operatorProject = await (await owner.page.request.post(host.api + '/v1/projects', {
      headers: operatorHeaders, data: { name: 'Operator', domain: 'operator.example.test' }
    })).json();
    const operatorRead = await owner.page.request.get(host.api + '/v1/projects/' + operatorProject.id, { headers: operatorHeaders });
    expect(operatorRead.status()).toBe(200);
    expect(Object.hasOwn(await operatorRead.json(), 'workspaceRef')).toBe(false);
    await owner.panel.getByText('Set up a workspace model').click();
    await expect(owner.panel.getByText(owner.ref, { exact: true })).toBeVisible();

    const runs = host.origin + '/api/research/projects/' + owner.id + '/runs';
    const captured = await owner.page.request.post(runs, { headers, data: {
      providerId: 'page-audit', capability: 'audit',
      input: { html: '<title>Stored private observation</title><h1>Evidence</h1>', url: 'https://researcher-one.example.test/' }
    } });
    expect(captured.status()).toBe(202);
    const runId = (await captured.json()).id;
    await expect.poll(async () => (await (await owner.page.request.get(runs + '/' + runId)).json()).status).toBe('completed');
    await owner.panel.getByRole('button', { name: 'Show recent research' }).click();
    const evidence = '/projects/' + owner.id + '/runs/' + runId;
    await expect(owner.panel.locator('a[href="' + evidence + '"]')).toBeVisible();
    await peer.panel.getByRole('button', { name: 'Show recent research' }).click();
    await expect(peer.panel.getByText('This project has no recorded research runs.')).toBeVisible();

    const ask = { action: 'ask', question: 'Show my most recent audit.', allowModel: true };
    await host.configureWorkspaceModels({ [owner.ref]: { ...profile, origin: 'http://remote.example' }, '*': profile });
    expect((await (await owner.page.request.get(owner.endpoint)).json()).modelConfigured).toBe(false);
    await host.configureWorkspaceModels({ [owner.ref]: profile, '*': profile });
    expect((await (await peer.page.request.get(peer.endpoint)).json()).modelConfigured).toBe(false);
    expect((await peer.page.request.post(peer.endpoint, { headers, data: { ...ask, workspaceRef: owner.ref } })).status()).toBe(503);
    expect((await peer.page.request.get(owner.endpoint)).status()).toBe(404);
    expect((await peer.page.request.post(owner.endpoint, { headers, data: ask })).status()).toBe(404);
    expect((await owner.page.request.post(owner.endpoint, { headers, data: { ...ask, allowModel: false } })).status()).toBe(400);
    expect(calls).toHaveLength(0);
    await owner.page.reload();
    const consent = owner.panel.getByRole('checkbox', { name: 'Send my questions to the workspace model' });
    await expect(consent).not.toBeChecked();
    await consent.check();
    await owner.panel.getByLabel('Research question').fill(ask.question);
    await owner.panel.getByRole('button', { name: 'Ask Ever SI' }).click();
    const link = owner.panel.locator('a[href="' + evidence + '"]');
    await expect(link).toBeVisible();
    expect(calls).toHaveLength(1);
    expect(calls[0].model).toBe(profile.model);
    expect(calls[0].credentialForwarded).toBe(false);
    expect(calls[0].messages.filter(message => message.role !== 'system')).toEqual([{ role: 'user', content: ask.question }]);
    expect(JSON.stringify(calls[0].messages)).not.toContain('Stored private observation');
    await owner.page.setViewportSize({ width: 1440, height: 900 });
    await owner.page.emulateMedia({ colorScheme: 'light' });
    await owner.page.screenshot({ path: test.info().outputPath('workspace-model-desktop.png') });
    await peer.page.setViewportSize({ width: 390, height: 844 });
    await peer.page.emulateMedia({ colorScheme: 'dark' });
    await peer.page.reload();
    const setup = peer.panel.getByText('Set up a workspace model');
    await setup.focus();
    await setup.press('Enter');
    await expect(peer.panel.getByText(peer.ref, { exact: true })).toBeVisible();
    expect(await peer.page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
    await setup.press('Enter');
    await peer.page.screenshot({ path: test.info().outputPath('workspace-model-mobile.png') });
    await link.click();
    await expect(owner.page).toHaveURL(host.origin + evidence);
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    model.closeAllConnections();
    await Promise.all([host.close(), new Promise(resolve => model.close(resolve))]);
  }
});
