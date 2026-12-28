// SPDX-License-Identifier: Apache-2.0
// The moment after a person who worked without an account signed up, while the server still moves what they did.
import type { Page } from '@playwright/test';
import { expect, greenBikes, harborCafe, test, type Workspace } from './either-app.ts';

const onItsWay = (page: Page) => page.getByRole('status').getByRole('heading', { name: 'Your work is moving into your account' });
const picker = (page: Page) => page.getByLabel('Project', { exact: true });

/** The server says that work is on its way, and lists no project, until the test lets it arrive. */
async function holdWork(page: Page, workspace: Workspace) {
  const work = { isAway: false, isThere: false, looks: 0 };
  workspace.projects = [];
  await page.route('**/api/boot', async (route) => {
    work.looks += 1;
    if (work.isAway) return route.fulfill({ status: 503, json: { status: 503, message: 'Not now.' } });
    const boot = await (await route.fetch()).json();
    return route.fulfill({ json: { ...boot, movingIn: !work.isThere } });
  });
  const arrive = () => {
    workspace.projects = [harborCafe, greenBikes];
    work.isThere = true;
  };
  return { work, arrive };
}

/** Which of the sentences stood on the page, for however short a time. */
async function watchFor(page: Page, sentences: string[]) {
  const seen: string[] = [];
  await page.exposeFunction('noteSentence', (sentence: string) => void seen.push(sentence));
  await page.addInitScript((wanted) => {
    const { noteSentence } = globalThis as unknown as { noteSentence(sentence: string): void };
    const look = () => {
      const shown = document.body?.innerText ?? '';
      for (const sentence of wanted) if (shown.includes(sentence)) noteSentence(sentence);
    };
    new MutationObserver(look).observe(document, { childList: true, subtree: true, characterData: true });
  }, sentences);
  return seen;
}

test('the work of a person who just signed up opens by itself, and nothing offers a new project before', async ({
  page,
  openAs,
  workspace,
}) => {
  const { arrive } = await holdWork(page, workspace);
  const seen = await watchFor(page, ['Create project']);
  await openAs('account');
  await expect(onItsWay(page)).toBeVisible();
  await expect(page.getByText('What you did before you signed in opens here by itself, usually within a few seconds.')).toBeVisible();
  arrive();
  // The page asks less often the longer it takes, every ten seconds at the most.
  await expect(picker(page)).toHaveValue('harbor-cafe', { timeout: 20_000 });
  await expect(onItsWay(page)).toHaveCount(0);
  await expect(page.locator('main header')).toContainText('harbor-cafe.example.com');
  expect(seen).toEqual([]);
});

test('the address of a project that is on its way opens it, also after the server was away', async ({ page, openAs, workspace }) => {
  const { work, arrive } = await holdWork(page, workspace);
  const seen = await watchFor(page, ['Create project', 'Project unavailable']);
  await openAs('account', '/projects/green-bikes/overview');
  await expect(onItsWay(page)).toBeVisible();
  work.isAway = true;
  const { looks } = work;
  await expect.poll(() => work.looks, { timeout: 20_000 }).toBeGreaterThan(looks + 1);
  await expect(onItsWay(page)).toBeVisible();
  work.isAway = false;
  arrive();
  await expect(picker(page)).toHaveValue('green-bikes', { timeout: 20_000 });
  await expect(onItsWay(page)).toHaveCount(0);
  expect(seen).toEqual([]);
});

test('a person can still add a project while their work is on its way', async ({ page, openAs, workspace }) => {
  await holdWork(page, workspace);
  await openAs('account', '/projects/new');
  await expect(page.getByRole('button', { name: 'Create project' })).toBeVisible();
  await expect(onItsWay(page)).toHaveCount(0);
});
