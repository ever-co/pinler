// SPDX-License-Identifier: Apache-2.0
// How the section "Mentions" reads: its contrast in both themes, and its width on a phone. With
// PINLER_MENTIONS_SCREENSHOTS set to a folder, each situation is also kept as a picture.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const mentions = '/projects/harbor-cafe/mentions';
const pictures = process.env.PINLER_MENTIONS_SCREENSHOTS;

type Theme = 'light' | 'dark';

async function readsWell(page: Page, theme: Theme, name: string, engine: string) {
  await page.emulateMedia({ colorScheme: theme });
  await noSeriousFinding(page);
  if (pictures) await page.screenshot({ path: `${pictures}/${engine}-${name}-${theme}.png`, fullPage: true });
}

async function inBothThemes(page: Page, name: string, engine: string) {
  await readsWell(page, 'light', name, engine);
  await readsWell(page, 'dark', name, engine);
}

const fitsTheScreen = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);

/** Every part of the section that a person opens, open at once. */
async function openEverything(page: Page) {
  const questions = page.getByRole('region', { name: 'Buyer questions' });
  await page.getByRole('region', { name: 'Ask them on a schedule' }).getByRole('button', { name: 'Preview the runs' }).click();
  await expect(page.getByRole('button', { name: 'Schedule 1 question' })).toBeVisible();
  await questions.getByRole('button', { name: 'Edit questions' }).click();
  await questions.getByLabel(/^Questions, one per line/).fill('How do I cut salon no-shows?\nWhat does salon booking software cost?');
  await questions.getByRole('button', { name: 'Suggest questions' }).click();
  await expect(questions.getByRole('list', { name: 'Suggested questions' })).toBeVisible();
  await questions.getByRole('button', { name: 'Add What is the best salon booking software?' }).click();
  await page.getByText('Questions', { exact: true }).first().click();
  const prospects = page.getByRole('region', { name: 'Prospects', exact: true });
  await prospects.locator('li', { hasText: 'Salon tools worth paying for' }).first().getByRole('button', { name: 'Skip' }).click();
  await prospects.getByText('Import addresses').click();
  await prospects.getByLabel(/^Page addresses or sites, one per line/).fill('example.org\nnot an address');
  await prospects.getByRole('button', { name: 'Import', exact: true }).click();
  await expect(prospects.getByText(/not an address: Not a web address\./)).toBeVisible();
  await prospects.getByText('Targeting', { exact: true }).click();
  await expect(prospects.getByRole('heading', { name: 'Blocked sites' })).toBeVisible();
}

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date('2026-12-20T09:30:00Z'));
});

const sizes = { wide: { width: 1440, height: 900 }, phone: { width: 375, height: 812 } };

for (const width of ['wide', 'phone'] as const) {
  test(`a section without anything yet reads in both themes and fits the screen, ${width}`, async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(sizes[width]);
    await openAs('mentions', mentions);
    await expect(page.getByText('No prospects yet')).toBeVisible();
    await expect(page.getByText('No cited pages yet')).toBeVisible();
    expect(await fitsTheScreen(page)).toBe(true);
    await inBothThemes(page, `empty-${width}`, testInfo.project.name);
  });

  test(`a section in use reads in both themes and fits the screen, ${width}`, async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(sizes[width]);
    await openAs('mentions-full', mentions);
    await expect(page.getByText('Leaves you out').first()).toBeVisible();
    await expect(page.getByText(/1–4 of 4/)).toBeVisible();
    expect(await fitsTheScreen(page)).toBe(true);
    await inBothThemes(page, `in-use-${width}`, testInfo.project.name);
  });

  // One theme at a time: with everything open the page is long, and an engine takes its time over the picture.
  for (const theme of ['light', 'dark'] as const) {
    test(`a section with every form open reads and fits the screen, ${width} and ${theme}`, async ({ page, openAs }, testInfo) => {
      test.slow();
      await page.setViewportSize(sizes[width]);
      await openAs('mentions-full', mentions);
      await openEverything(page);
      expect(await fitsTheScreen(page)).toBe(true);
      await readsWell(page, theme, `open-${width}`, testInfo.project.name);
    });
  }
}

const panelOf = (page: Page) => page.getByRole('region', { name: 'Pitches', exact: true });

async function openPitch(page: Page, state: string, name: string) {
  const panel = panelOf(page);
  await panel.getByLabel('Show').selectOption(state);
  await panel.getByRole('button', { name: `Open the pitch for ${name}`, exact: true }).click();
  return panel;
}

/** The settings of the pitches, and a pitch in each state, with what a person sees and does in it. */
const pitches = {
  settings: async (page: Page) => {
    const panel = panelOf(page);
    await panel.getByText('Sender', { exact: true }).click();
    await panel.getByText('Follow-ups', { exact: true }).click();
    await panel.getByText('Approve several (2)').click();
    await expect(panel.getByLabel('Days without an answer')).toBeVisible();
  },
  draft: async (page: Page) => {
    const panel = await openPitch(page, 'draft', 'The 9 best salon booking apps');
    await panel.getByRole('button', { name: 'Find contacts' }).click();
    await expect(panel.getByText('Dana Reyes', { exact: true })).toBeVisible();
    await panel.getByText('The page as Pinler read it').click();
    await panel.getByRole('button', { name: 'Skip', exact: true }).click();
  },
  'to-fix': async (page: Page) => {
    const panel = await openPitch(page, 'draft', 'Salon software news');
    await expect(panel.getByText('Fix the 3 checks marked to fix, then approve.')).toBeVisible();
  },
  approved: async (page: Page) => {
    const panel = await openPitch(page, 'approved', 'Tools for a small salon');
    await expect(panel.getByRole('link', { name: 'Open in mail app' })).toBeVisible();
  },
  'follow-up': async (page: Page) => {
    const panel = await openPitch(page, 'sent', 'The salon weekly');
    await expect(panel.getByRole('button', { name: 'Prepare the follow-up', exact: true })).toBeVisible();
  },
  'needs-you': async (page: Page) => {
    const panel = await openPitch(page, 'sent', 'The booking directory');
    await expect(panel.getByText(/^It names a price or a fee/)).toBeVisible();
  },
  live: async (page: Page) => {
    const panel = await openPitch(page, 'sent', 'Salon magazine');
    await expect(panel.getByText('Their page carries the mention.')).toBeVisible();
  },
};

for (const [name, arrange] of Object.entries(pitches)) {
  for (const width of ['wide', 'phone'] as const) {
    test(`a pitch reads in both themes and fits the screen, ${name} and ${width}`, async ({ page, openAs }, testInfo) => {
      test.slow();
      await page.setViewportSize(sizes[width]);
      await openAs('mentions-pitches', mentions);
      await arrange(page);
      expect(await fitsTheScreen(page)).toBe(true);
      await inBothThemes(page, `pitch-${name}-${width}`, testInfo.project.name);
    });
  }
}

for (const width of ['wide', 'phone'] as const) {
  test(`the outreach report reads in both themes, ${width}`, async ({ page, openAs }, testInfo) => {
    await page.setViewportSize(sizes[width]);
    await openAs('mentions-pitches', '/print/outreach/harbor-cafe');
    await expect(page.getByRole('table', { name: 'Outreach threads' })).toBeVisible();
    await inBothThemes(page, `report-${width}`, testInfo.project.name);
  });
}

const lists = /\/api\/v1\/projects\/harbor-cafe\/(?:buyer-questions|cited-pages|prospects|outreach|pitches)/;

test('while the lists are read, each panel says so with grey rows', async ({ page, openAs }, testInfo) => {
  let letGo = () => {};
  const held = new Promise<void>((done) => {
    letGo = done;
  });
  await page.route(lists, async (route) => {
    await held;
    await route.continue();
  });
  await openAs('mentions-full', mentions);
  for (const words of ['Loading buyer questions…', 'Loading cited pages…', 'Loading prospects…', 'Loading pitches…']) {
    await expect(page.getByText(words)).toBeVisible();
  }
  await inBothThemes(page, 'loading-wide', testInfo.project.name);
  letGo();
  await expect(page.getByText(/1–4 of 4/)).toBeVisible();
  await expect(page.getByText('Loading buyer questions…')).toHaveCount(0);
});

test('a list that cannot be read says why in its panel', async ({ page, openAs }, testInfo) => {
  const message = 'The database did not answer. Try again in a minute.';
  await page.route(lists, (route) => route.fulfill({ status: 503, json: { status: 503, code: 'unavailable', message } }));
  await openAs('mentions-full', mentions);
  await expect(page.getByRole('alert')).toHaveText(Array.from({ length: 5 }, () => message));
  await inBothThemes(page, 'failed-wide', testInfo.project.name);
});
