// SPDX-License-Identifier: Apache-2.0
import { defineConfig, devices } from '@playwright/test';

// Each worktree may take its own port, so that several of them run their browser tests at once.
const port = Number(process.env.PINLER_STAND_IN_PORT ?? 24411);
const newApp = `http://127.0.0.1:${port}`;
// With the keys of a running reference app, the tests that hold for both apps run there.
const isOldApp = process.env.PINLER_OLD_APP_KEYS !== undefined;
const address = isOldApp ? 'http://127.0.0.1:24311' : newApp;
// The folder of the built app, or the address of a running server that hands it out.
const files = process.env.PINLER_TEST_FILES ?? 'dist-fixture';

// The menu of the old app has one entry per page. This app has areas, and `areas-navigation.spec.ts` holds for them.
const oldMenu = ['*frame-navigation.spec.ts', '*frame-narrow.spec.ts'];

const chromium = { name: 'chromium', testIgnore: isOldApp ? [] : oldMenu, use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } } };
const webkit = {
  name: 'webkit',
  // In this engine Tab visits form controls only, unless the person set it otherwise, so it cannot walk the links.
  testIgnore: ['*keyboard.spec.ts', ...oldMenu],
  use: { ...devices['Desktop Safari'], viewport: { width: 1440, height: 900 } },
};

// Both engines every time: people open the app in Chromium and in WebKit, the engine of desktop windows.
function enginesFor(isOldApp: boolean) {
  // The old app runs in Chromium only: the reference app is served over plain http and marks its session cookie secure.
  if (isOldApp) return [chromium];
  return [chromium, webkit];
}

export default defineConfig({
  testDir: 'tests/e2e',
  testMatch: isOldApp ? 'frame-*.spec.ts' : '*.spec.ts',
  fullyParallel: true,
  workers: process.env.CI ? 1 : 2,
  retries: 0,
  timeout: 90_000,
  expect: { timeout: 10_000 },
  reporter: [['list']],
  use: { baseURL: address, video: 'on', trace: 'retain-on-failure' },
  projects: enginesFor(isOldApp),
  webServer: isOldApp
    ? undefined
    : {
        command: `node tests/stand-in/server.ts ${files} ${port}`,
        url: newApp,
        reuseExistingServer: false,
      },
});
