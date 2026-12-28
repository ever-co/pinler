// SPDX-License-Identifier: Apache-2.0
// A plan before the yes, while a person changes it by keyboard and by touch, and while it runs, at every width and in
// both themes.
import type { Page } from '@playwright/test';
import { noSeriousFinding } from './accessibility.ts';
import { expect, test } from './browser.ts';

const listOf = (page: Page, name: string) => page.getByRole('list', { name });
const stepsOf = (page: Page, name: string) => listOf(page, name).locator('> li');
const changed = (page: Page) => stepsOf(page, 'Changed plan');
/** The button with the words of a step, by the place it stands at. */
const stepAt = (page: Page, place: number) => page.getByRole('button', { name: `Step ${place} of ` });
const specimen = (page: Page, name: string) => page.getByRole('region', { name });
const editor = (page: Page) => specimen(page, 'Plan a person changes');
const isAsWideAsThePage = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);

test.beforeEach(({ openAs }) => openAs('key', '/kit/plans'));

test('a plan says before the yes what each step changes, how that is undone, what it costs and what leaves', async ({ page }) => {
  const steps = stepsOf(page, 'Proposed plan');
  await expect(steps).toHaveCount(5);
  await expect(steps.nth(0)).toContainText('Inbox · Changes nothing');
  await expect(steps.nth(0)).toContainText('up to 0.02 USD');
  const drafts = steps.nth(2);
  await expect(drafts.getByRole('term')).toHaveText(['Changes', 'Undo', 'Leaves Pinler']);
  await expect(drafts.getByRole('definition')).toHaveText([
    'Up to 12 drafts in the inbox',
    'Takes back every draft nobody has changed or sent',
    'The question and your pages, to the model Aster 2 at Halden AI',
  ]);
  await expect(steps.nth(1).getByRole('term')).toHaveCount(0);
  await expect(steps.nth(4)).not.toContainText('Changes');
  const plan = specimen(page, 'Plan that waits for a yes');
  await expect(plan).toContainText('At most 0.75 USD. 3.88 USD are left this month.');
  await expect(plan).toContainText('Done when every question from this week has a draft or a reason why not.');
});

test('the keys move through the steps, open one, move it, take it out and bring it back', async ({ page }) => {
  const said = editor(page).getByRole('status');
  await stepAt(page, 1).focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect(stepAt(page, 3)).toBeFocused();
  await expect(stepAt(page, 3)).toHaveAccessibleName('Step 3 of 5, Write a draft for each question, up to 12');

  await page.keyboard.press('Alt+ArrowUp');
  await expect(said).toHaveText('Step 3 is now step 2');
  await expect(changed(page).nth(1)).toContainText('Write a draft for each question');
  await expect(stepAt(page, 2)).toBeFocused();

  await page.keyboard.press('Delete');
  await expect(said).toHaveText('Step 2 is out: Write a draft for each question, up to 12');
  await expect(changed(page)).toHaveCount(4);
  await expect(editor(page)).toContainText('At most 0.15 USD.');
  await expect(stepAt(page, 2)).toBeFocused();

  await page.keyboard.press('ControlOrMeta+z');
  await expect(said).toHaveText('Step 2 is back: Write a draft for each question, up to 12');
  await expect(stepAt(page, 2)).toBeFocused();
  await page.keyboard.press('ControlOrMeta+z');
  await expect(said).toHaveText('Step 2 is now step 3');
  await expect(stepAt(page, 3)).toBeFocused();
  await expect(editor(page).getByRole('button', { name: 'Undo' })).toHaveCount(0);

  await page.keyboard.press('Home');
  await expect(stepAt(page, 1)).toBeFocused();
  await page.keyboard.press('Alt+ArrowUp');
  await expect(changed(page).nth(0)).toContainText('Read the conversations');
  await page.keyboard.press('End');
  await expect(stepAt(page, 5)).toBeFocused();
});

test('Enter opens the fields of a step, a new number changes the sum, and Escape goes back to the step', async ({ page }) => {
  await stepAt(page, 3).focus();
  await page.keyboard.press('Enter');
  await expect(stepAt(page, 3)).toHaveAttribute('aria-expanded', 'true');
  await expect(page.getByRole('textbox', { name: 'What to do' })).toBeFocused();
  // Inside a field the keys belong to the field.
  await page.keyboard.press('End');
  await page.keyboard.press('Delete');
  await expect(changed(page)).toHaveCount(5);
  await page.getByRole('spinbutton', { name: 'How many at most' }).fill('6');
  await page.keyboard.press('Tab');
  await expect(editor(page)).toContainText('At most 0.45 USD.');
  await expect(page.getByRole('spinbutton', { name: 'How many at most' })).toHaveValue('6');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('textbox', { name: 'What to do' })).toHaveCount(0);
  await expect(stepAt(page, 3)).toBeFocused();
});

test('a change that leaves a later step without what it needs says so at that step', async ({ page }) => {
  await stepAt(page, 1).focus();
  await page.keyboard.press('Delete');
  await expect(changed(page).nth(1)).toContainText('This step needs the conversations of a step before it.');
  await expect(page.getByRole('button', { name: 'Approve this plan' })).toBeDisabled();
  await editor(page).getByRole('button', { name: 'Undo' }).click();
  await expect(page.getByRole('button', { name: 'Approve this plan' })).toBeEnabled();
});

test('a new step comes in behind the one a person holds, and its fields are open', async ({ page }) => {
  await stepAt(page, 2).focus();
  await page.keyboard.press('+');
  await page.getByRole('dialog', { name: 'Add a step' }).getByRole('button', { name: 'Say what your pages do not answer' }).click();
  await expect(changed(page).nth(2)).toContainText('Say what your pages do not answer');
  await expect(editor(page).getByRole('status')).toHaveText('Step 3 is new');
  await expect(page.getByRole('textbox', { name: 'What to do' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(stepAt(page, 3)).toBeFocused();
});

test('by touch the menu of a step does the same as the keys', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  const menuOf = (place: number) => changed(page).nth(place - 1).getByRole('button', { name: /^More for: / });
  await menuOf(1).click();
  await expect(page.getByRole('menuitem')).toHaveText(['Change', 'Move up', 'Move down', 'Add a step below', 'Take out']);
  await expect(page.getByRole('menuitem', { name: 'Move up' })).toBeDisabled();
  await page.getByRole('menuitem', { name: 'Move down' }).click();
  await expect(editor(page).getByRole('status')).toHaveText('Step 1 is now step 2');
  await expect(menuOf(2)).toBeFocused();
  await menuOf(5).click();
  await page.getByRole('menuitem', { name: 'Take out' }).click();
  await expect(changed(page)).toHaveCount(4);
  await expect(stepAt(page, 4)).toBeFocused();
  await editor(page).getByRole('button', { name: 'Undo' }).click();
  await expect(changed(page)).toHaveCount(5);
  // The button at the end adds a step there, and its fields are open as well.
  await editor(page).getByRole('button', { name: 'Add a step', exact: true }).click();
  await page.getByRole('dialog', { name: 'Add a step' }).getByRole('button', { name: 'Say what your pages do not answer' }).click();
  await expect(editor(page).getByRole('status')).toHaveText('Step 6 is new');
  await expect(page.getByRole('textbox', { name: 'What to do' })).toBeFocused();
});

test('a run is heard once for each step that changes, and every state stands in words', async ({ page }) => {
  const run = specimen(page, 'Plan that runs');
  await expect(stepsOf(page, 'Running plan')).toContainText(['Done', 'Working', 'Not started', 'Not started', 'Not started']);
  await expect(run.getByRole('status')).toHaveText('');
  await run.getByRole('button', { name: 'Let it work' }).click();
  await expect(run.getByRole('status')).toHaveText(
    'Step 2 of 5, Read the pages that could hold the answer, up to 10: Done. Step 3 of 5, Write a draft for each question, up to 12: Working',
  );
  await run.getByRole('button', { name: 'Let it work' }).click();
  await expect(stepsOf(page, 'Running plan')).toContainText(['Done', 'Done', 'Done', 'Failed', 'Waits for you']);
  await expect(listOf(page, 'Running plan').locator('[aria-current="step"]')).toContainText(['You read the drafts']);
  await expect(stepsOf(page, 'Finished plan')).toContainText(['Done', 'Done', 'Left out', 'Failed', 'Waits for you']);
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`no accessibility finding in ${colorScheme}, and nothing wider than the page at any width`, async ({ page }, info) => {
    await page.emulateMedia({ colorScheme });
    await stepAt(page, 3).click();
    for (const width of [1440, 1000, 700, 375, 320]) {
      await page.setViewportSize({ width, height: 900 });
      await expect.poll(() => isAsWideAsThePage(page), `at ${width} px`).toBe(true);
      if (width !== 1440 && width !== 375) continue;
      await noSeriousFinding(page);
      await page.screenshot({ path: `test-results/plans-${info.project.name}-${colorScheme}-${width}.png`, fullPage: true });
    }
    await changed(page).first().getByRole('button', { name: /^More for: / }).click();
    await noSeriousFinding(page);
  });
}
