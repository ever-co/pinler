// SPDX-License-Identifier: Apache-2.0
// Light, dark or the system's: `data-theme` on <html> (absent: the system's), kept per browser under the key every Ever
// app uses. Ported from Ever Platform (`ever-co/platform`, `packages/shell/app-shell/src/theme.ts` at 26429b81).

export type ThemeChoice = 'system' | 'light' | 'dark';

export const themeChoices: readonly ThemeChoice[] = ['light', 'dark', 'system'];

export const themeStorageKey = 'ever.theme';

const deviceDark = '(prefers-color-scheme: dark)';

/**
 * Applies a kept choice before the first paint, so a dark page never flashes white. The entry page carries it inline,
 * with the nonce of the answer; `theme.test.ts` holds the two the same.
 */
export function prePaintScript(): string {
  return `try{var t=localStorage.getItem("${themeStorageKey}");if(t==="light"||t==="dark")document.documentElement.dataset.theme=t}catch(e){}`;
}

export function readTheme(): ThemeChoice {
  if (typeof document === 'undefined') return 'system';
  const value = document.documentElement.dataset.theme;
  if (value === 'light' || value === 'dark') return value;
  return 'system';
}

function keep(choice: ThemeChoice) {
  try {
    if (choice === 'system') localStorage.removeItem(themeStorageKey);
    else localStorage.setItem(themeStorageKey, choice);
  } catch {
    // Storage is closed (a private window): the choice lasts for this page only.
  }
}

export function applyTheme(choice: ThemeChoice): void {
  const root = document.documentElement;
  if (choice === 'system') delete root.dataset.theme;
  else root.dataset.theme = choice;
  keep(choice);
}

/** Whether the page is dark now: the chosen theme, or the device's when none is chosen. */
export function isDarkNow(): boolean {
  const choice = readTheme();
  if (choice !== 'system') return choice === 'dark';
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
  return window.matchMedia(deviceDark).matches;
}

/** Calls `changed` whenever the theme in effect may have changed: another control, another tab, the device. */
export function watchTheme(changed: () => void): () => void {
  const observer = new MutationObserver(changed);
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
  const device = typeof window.matchMedia === 'function' ? window.matchMedia(deviceDark) : undefined;
  device?.addEventListener('change', changed);
  const fromOtherTab = (event: StorageEvent) => {
    if (event.key !== themeStorageKey) return;
    const value = event.newValue;
    const choice = value === 'light' || value === 'dark' ? value : 'system';
    if (choice === 'system') delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = choice;
  };
  window.addEventListener('storage', fromOtherTab);
  return () => {
    observer.disconnect();
    device?.removeEventListener('change', changed);
    window.removeEventListener('storage', fromOtherTab);
  };
}
