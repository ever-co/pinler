// SPDX-License-Identifier: Apache-2.0
// A stand-in of a test build steps aside for the feature of the release that takes its place (`src/features.ts`). What a
// test proves of the frame it proves on whatever stands there. The steps that need what a stand-in shows at such a place
// run while the stand-in is there; the feature that comes proves its own in the same pull request.
import { standInFeatures } from '@ever-pinler/feature-fixture';
import { expect, type Page } from '@playwright/test';
import { features, standInsBeside } from '../../src/features.ts';

const standing = new Set(standInsBeside(features, standInFeatures).map(({ id }) => id));

/** Whether the stand-in still holds its place in the test build. */
function standsIn(id: string): boolean {
  return standing.has(id);
}

/** Takes the steps that need what the stand-in shows, while it holds its place. */
export async function whileStandingIn(id: string, steps: () => Promise<void>) {
  if (standsIn(id)) await steps();
}

/** The sign-in screen, whichever feature draws it: the workspace is gone, and a page stands in its place. */
export async function expectSignInScreen(page: Page) {
  await expect(page.locator('.sidebar')).toHaveCount(0);
  const heading = page.getByRole('heading', { level: 1 });
  await expect(heading).not.toHaveText('Page not found');
  await whileStandingIn('fixture-sign-in', () => expect(heading).toHaveText('Sign in'));
}
