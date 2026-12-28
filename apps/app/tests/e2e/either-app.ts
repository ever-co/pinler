// SPDX-License-Identifier: Apache-2.0
// The tests named `frame-*` find things by role, label and text, so one file holds for this app and for the old one it
// replaces. `PINLER_OLD_APP_KEYS` names the key file of a running reference app (tools/reference-app.mjs), and then they
// run there. The browser answers for the projects itself, so a test writes nothing into either app.
import { readFileSync } from 'node:fs';
import type { Project } from '@ever-pinler/runtime-api-client';
import type { BrowserContext, Page, Route } from '@playwright/test';
import { expect, test as base } from './browser.ts';

const oldAppKeys = process.env.PINLER_OLD_APP_KEYS;
export const isOldApp = oldAppKeys !== undefined;

export const harborCafe: Project = {
  id: 'harbor-cafe',
  name: 'Harbor Cafe',
  domain: 'harbor-cafe.example.com',
  market: 'US',
  language: 'en',
};
export const greenBikes: Project = { ...harborCafe, id: 'green-bikes', name: 'Green Bikes', domain: 'green-bikes.example.com' };

export interface Workspace {
  projects: Project[];
  /** Answers this instead of the list. */
  listAnswer?: { status: number; body: unknown };
  /** The list waits for it. */
  listWaits?: Promise<void>;
  signOutFails?: string;
}

async function answerProjects(route: Route, workspace: Workspace) {
  const request = route.request();
  if (request.method() === 'POST') {
    const form = request.postDataJSON();
    const project = { ...form, id: form.domain.replaceAll('.', '-') };
    workspace.projects = [project, ...workspace.projects];
    return route.fulfill({ status: 201, json: project });
  }
  await workspace.listWaits;
  if (workspace.listAnswer) return route.fulfill({ status: workspace.listAnswer.status, json: workspace.listAnswer.body });
  const query = new URL(request.url()).searchParams;
  const offset = Number(query.get('offset'));
  return route.fulfill({ json: workspace.projects.slice(offset, offset + Number(query.get('limit'))) });
}

async function answerSignOut(route: Route, workspace: Workspace) {
  if (route.request().method() !== 'DELETE' || !workspace.signOutFails) return route.fallback();
  return route.fulfill({ status: 503, json: { message: workspace.signOutFails } });
}

async function answerInBrowser(page: Page, workspace: Workspace) {
  // The sections of the old app ask for the made-up projects, which its server does not know.
  await page.route(/\/api\/(research|assistant)\//, (route) => route.fulfill({ status: 404, json: { message: 'Not found.' } }));
  await page.route(/\/api\/(research|v1)\/projects(\?|$)/, (route) => answerProjects(route, workspace));
  await page.route('**/api/session', (route) => answerSignOut(route, workspace));
}

async function enterOldApp(context: BrowserContext, address: string) {
  const keys = JSON.parse(readFileSync(oldAppKeys ?? '', 'utf8'));
  const answer = await context.request.post(`${address}/api/session`, {
    data: { token: keys.workspaces.empty },
    headers: { origin: address },
  });
  expect(answer.status()).toBe(200);
}

interface Fixtures {
  /** What stands behind the page. A test changes it before it opens an address. */
  workspace: Workspace;
  /** Opens an address for somebody with a key. */
  open: (address?: string) => Promise<void>;
  openSignedOut: (address: string) => Promise<void>;
}

export const test = base.extend<Fixtures>({
  workspace: async ({ page, problems }, use) => {
    const workspace: Workspace = { projects: [harborCafe, greenBikes] };
    await answerInBrowser(page, workspace);
    await use(workspace);
    if (isOldApp) problems.splice(0);
  },
  open: async ({ page, context, baseURL, openAs, workspace: _answers }, use) => {
    let isSignedIn = false;
    await use(async (address = '/') => {
      if (!isOldApp) return openAs('key', address);
      if (!isSignedIn) await enterOldApp(context, baseURL ?? '');
      isSignedIn = true;
      await page.goto(address);
    });
  },
  openSignedOut: async ({ page, openAs, workspace: _answers }, use) => {
    await use(async (address) => {
      if (isOldApp) await page.goto(address);
      else await openAs('nobody', address);
    });
  },
});
export { expect };
