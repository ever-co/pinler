// SPDX-License-Identifier: Apache-2.0
import { test as base, expect } from '@playwright/test';
import { addresses } from './addresses.ts';
import { type Pinler, startPinler } from './pinler.ts';

interface Fixtures {
  /** The clock of the system is back before each test, whatever the test before it did. */
  ownTime: undefined;
}

export const test = base.extend<Fixtures, { pinler: Pinler }>({
  pinler: [
    // Playwright reads the names of the fixtures from this pattern, so it stands here though it is empty.
    async ({}, use) => {
      const pinler = await startPinler();
      await use(pinler);
      await pinler.close();
    },
    { scope: 'worker', auto: true, timeout: 90_000 },
  ],
  baseURL: addresses.web,
  ownTime: [
    async ({ pinler }, use) => {
      await pinler.setClock(null, true);
      await use(undefined);
    },
    { auto: true },
  ],
});
export { addresses, keys } from './addresses.ts';
export {
  disconnect,
  expectOpenPage,
  expectProject,
  expectSignedIn,
  expectVisitor,
  openFootMenu,
  openPage,
} from '../../tests/e2e/menu.ts';
export { expect };
