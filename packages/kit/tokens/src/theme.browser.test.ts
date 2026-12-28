// SPDX-License-Identifier: Apache-2.0
import { afterEach, expect, test } from 'vitest';
import { applyTheme, isDarkNow, readTheme, themeStorageKey, watchTheme } from './theme.ts';

const root = document.documentElement;
const deviceIsDark = () => window.matchMedia('(prefers-color-scheme: dark)').matches;

afterEach(() => applyTheme('system'));

test('a choice is set on the page and kept, and the system choice keeps nothing', () => {
  applyTheme('dark');
  expect(root.dataset.theme).toBe('dark');
  expect(localStorage.getItem(themeStorageKey)).toBe('dark');
  expect(readTheme()).toBe('dark');
  expect(isDarkNow()).toBe(true);
  applyTheme('light');
  expect(isDarkNow()).toBe(false);
  applyTheme('system');
  expect(root.dataset.theme).toBeUndefined();
  expect(localStorage.getItem(themeStorageKey)).toBeNull();
  expect(readTheme()).toBe('system');
  expect(isDarkNow()).toBe(deviceIsDark());
});

test('the tokens follow the choice, whatever the device says', () => {
  const link = document.createElement('style');
  link.textContent = ":root{--probe:light}:root[data-theme='dark']{--probe:dark}";
  document.head.append(link);
  applyTheme('dark');
  expect(getComputedStyle(root).getPropertyValue('--probe')).toBe('dark');
  applyTheme('light');
  expect(getComputedStyle(root).getPropertyValue('--probe')).toBe('light');
  link.remove();
});

test('a watcher hears a choice made elsewhere on the page', async () => {
  let heard = 0;
  const stop = watchTheme(() => {
    heard += 1;
  });
  applyTheme('dark');
  await new Promise((done) => setTimeout(done, 0));
  expect(heard).toBeGreaterThan(0);
  stop();
});
