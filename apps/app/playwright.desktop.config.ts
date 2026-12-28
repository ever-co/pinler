// SPDX-License-Identifier: Apache-2.0
// The tests of a local owner against a running server of the profile `desktop` with the example module `words`, built
// with the fixture app (`build:fixture`). `PINLER_DESKTOP_URL` is its address, `PINLER_SERVER_PROGRAM` the program
// `ever-pinler-server` and `PINLER_DATA_DIR` the data folder of that server. The default configuration runs the same
// files against the stand-in.
import { defineConfig, devices } from '@playwright/test';

const address = process.env.PINLER_DESKTOP_URL;
if (address === undefined) throw new Error('Set PINLER_DESKTOP_URL to the address of the running server.');

export default defineConfig({
  testDir: 'tests/e2e',
  testMatch: 'desktop-*.spec.ts',
  // Both engines share the one server, and the tests switch its modules, so they run one after the other.
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 90_000,
  expect: { timeout: 10_000 },
  reporter: [['list']],
  outputDir: 'test-results/desktop',
  use: { baseURL: address, video: 'on', trace: 'retain-on-failure' },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } } },
    { name: 'webkit', use: { ...devices['Desktop Safari'], viewport: { width: 1440, height: 900 } } },
  ],
});
