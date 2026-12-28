// SPDX-License-Identifier: Apache-2.0
import AxeBuilder from '@axe-core/playwright';
import { expect, type Page, test } from '@playwright/test';

/**
 * Waits until nothing fades any more. A change of the theme fades for a moment, and a colour halfway has no contrast.
 *
 * It asks for the state again and again: the promise of a fade inside closed `<details>` never resolves in Chromium,
 * although the fade is over.
 */
async function fadesAreOver(page: Page) {
  const isFading = () =>
    document.getAnimations().some((one) => {
      // What turns forever, such as the mark of something that loads, never ends.
      const ends = Number.isFinite(one.effect?.getComputedTiming().endTime);
      return ends && one.playState === 'running';
    });
  await expect.poll(() => page.evaluate(isFading), { message: 'the fades of the page end', intervals: [20] }).toBe(false);
}

/**
 * Scans the page and expects no serious or critical finding.
 *
 * The scan runs in one evaluate of the page: it still reaches frames of the same origin, and the scan that also
 * reaches frames of other origins costs WebKit up to 20 s more. A page that shows a frame of another origin passes
 * `{ otherOrigins: true }`.
 */
export async function noSeriousFinding(page: Page, options: { otherOrigins?: boolean } = {}) {
  await test.step(
    'Scan for accessibility findings',
    async () => {
      await fadesAreOver(page);
      const { violations } = await new AxeBuilder({ page }).setLegacyMode(!options.otherOrigins).analyze();
      const serious = violations.filter((violation) => violation.impact === 'serious' || violation.impact === 'critical');
      expect(serious.map((violation) => `${violation.id}: ${violation.nodes.map((node) => node.html).join(' ')}`)).toEqual([]);
    },
    { box: true },
  );
}
