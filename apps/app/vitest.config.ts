// SPDX-License-Identifier: Apache-2.0
import solid from '@solidjs/vite-plugin';
import tailwind from '@tailwindcss/vite';
import { playwright } from '@vitest/browser-playwright';
import { defineConfig } from 'vitest/config';

// Only source folders: the workspace links under node_modules lead to the same files again.
const sources = ['../../packages/{contract,features,kit,runtime}/*/src', '../../packages/shell/src'];
const filesNamed = (ending: string) => sources.map((folder) => `${folder}/**/*${ending}`);

// `unit` needs no browser. `components` draws in the same two engines as the browser tests. `release` builds the
// app twice, so it runs with `pnpm test` and not with every unit run.
//
// `test:components` runs two files at a time. With more, a busy machine takes the first click of a file to the frame of the file
// before it, which is gone ("Frame was detached").
export default defineConfig({
  test: {
    projects: [
      {
        test: {
          name: 'unit',
          environment: 'node',
          include: [...filesNamed('.test.ts'), 'src/**/*.test.ts', 'tests/unit/**/*.test.ts'],
          exclude: [...filesNamed('.browser.test.ts'), 'src/**/*.browser.test.ts', 'src/gallery/release.test.ts'],
        },
      },
      {
        test: {
          name: 'release',
          environment: 'node',
          include: ['src/gallery/release.test.ts'],
        },
      },
      {
        plugins: [solid(), tailwind()],
        test: {
          name: 'components',
          include: [
            ...filesNamed('.browser.test.ts'),
            ...filesNamed('.browser.test.tsx'),
            'src/**/*.browser.test.{ts,tsx}',
          ],
          browser: {
            enabled: true,
            headless: true,
            provider: playwright(),
            instances: [{ browser: 'chromium' }, { browser: 'webkit' }],
          },
        },
      },
    ],
  },
});
