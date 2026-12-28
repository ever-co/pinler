// SPDX-License-Identifier: Apache-2.0
// The browser tests against the real server. Each lane starts one with an empty database, see `e2e/frame`.
import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';
import { waitingTests } from '../../tools/waiting-tests.mjs';

const root = fileURLToPath(new URL('../..', import.meta.url));

export default defineConfig({
  testDir: 'e2e',
  testMatch: '**/*.spec.{ts,mjs}',
  testIgnore: waitingTests(root).map(({ file }) => `**/${file}`),
  workers: process.env.CI ? 1 : 2,
  retries: 0,
  timeout: 90_000,
  expect: { timeout: 10_000 },
  reporter: [['list']],
  outputDir: 'test-results/server',
  use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, video: 'on', trace: 'retain-on-failure' },
});
