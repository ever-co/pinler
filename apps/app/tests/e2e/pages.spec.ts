// SPDX-License-Identifier: Apache-2.0
// The list of pages the build writes for the server says the same as the app: which address opens a page, and what a
// page says whose module is switched off or not installed.
import type { PageStateName } from '@ever-pinler/kit-ui';
import type { Boot } from '@ever-pinler/runtime-web-client';
import type { Page as Entry, PageList } from '@ever-pinler/shell/page-list';
import { expect, test } from './browser.ts';

const missing = 'not_installed';
const off = 'off_workspace';

// The gallery of the kit shows every state with made-up data, and there it says nothing about the page.
const inGallery = '[data-kit-gallery] *';

/** What the server will read from the list. The page names the state it is in the same way. */
function refusalOf({ needs = [] }: Entry, { modules, modulesOff }: Boot): PageStateName | undefined {
  const installed = [...modules, ...modulesOff];
  if (!needs.every((module) => installed.includes(module))) return missing;
  if (!needs.every((module) => modules.includes(module))) return off;
  return undefined;
}

const addressOf = ({ path }: Entry) => path.replace(':project', 'harbor-cafe').replace(/:\w+/, '7');

// The list is walked in four parts, every fourth page in each. In one walk it is over 90 pages, which took WebKit more
// than ten minutes while builds ran beside it. A part took up to five there, so the limit is that of one walk before.
// It only ends a test that hangs: one slow page still fails its own wait.
const parts = [0, 1, 2, 3];

for (const [scene, refusals] of [
  ['all-modules', 0],
  ['left-out', 61],
] as const) {
  for (const part of parts) {
    test(`each page of the list is there or says why, as ${scene}, part ${part + 1}`, async ({ page, openAs }) => {
      test.setTimeout(600_000);
      await openAs(scene);
      const { pages }: PageList = await (await page.request.get('/pages.json')).json();
      const boot: Boot = await (await page.request.get('/api/boot')).json();
      expect(pages.filter((entry) => refusalOf(entry, boot))).toHaveLength(refusals);
      for (const entry of pages.filter((_, place) => place % parts.length === part)) {
        const address = addressOf(entry);
        expect(address).toMatch(new RegExp(entry.pattern));
        const answer = await page.goto(address);
        const refusal = page.locator(`:is([data-state="${missing}"], [data-state="${off}"]):not(${inGallery})`);
        const expected = refusalOf(entry, boot);
        expect(answer?.status(), address).toBe(expected === missing ? 404 : 200);
        await expect(page.getByRole('heading', { level: 1 }), address).toBeVisible();
        await expect(refusal, address).toHaveCount(expected ? 1 : 0);
        if (expected) await expect(refusal, address).toHaveAttribute('data-state', expected);
      }
    });
  }
}

test('a slash at the end opens the same page', async ({ page, openAs }) => {
  await openAs('key', '/settings/');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Settings');
  await page.goto('/projects/harbor-cafe/alerts/');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Alerts');
});
