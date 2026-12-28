// SPDX-License-Identifier: Apache-2.0
// The rules of the command palette, apart from its dialog (`command-palette.tsx`): what an entry is, how a search
// finds entries, and the shortcut that opens it. The frame fills it from what it already knows: the pages of the open
// project and of the workspace (`palette-places.ts`), the projects and what can be created. Nothing is read for it.
// Ported from Ever Platform (`ever-co/platform`, `packages/shell/app-shell/src/command-palette.ts` at 26429b81).
import type { IconName } from '@ever-pinler/kit-ui';

/** The groups of the palette, in the order it shows them. */
export const paletteGroups = ['sections', 'projects', 'workspace', 'create'] as const;

export type PaletteGroup = (typeof paletteGroups)[number];

/** Why a page does not simply open. */
export type PaletteState = 'offWorkspace' | 'onlyOwners' | 'onlyEditors';

export interface PaletteItem {
  /** Unique in the palette: the id of its option is made from it. */
  id: string;
  group: PaletteGroup;
  label: string;
  /** Where it belongs, shown after the label and searched too. */
  hint?: string;
  /** Other names people look for, such as the ones a page had before. They are searched and not shown. */
  words?: readonly string[];
  state?: PaletteState;
  href: string;
  icon?: IconName;
}

/** Lower case and without accents, so "Café" is found by "cafe" and the other way. */
export function normalize(words: string): string {
  return words.normalize('NFD').replace(/\p{M}/gu, '').toLocaleLowerCase();
}

/**
 * The entries that hold every word of the query in their label, their hint or their other names, group by group; every
 * entry for an empty query. In a group, an entry whose label starts with the query comes first, and after it one whose
 * other name does.
 */
export function filterPalette(items: readonly PaletteItem[], query: string): readonly PaletteItem[] {
  const terms = normalize(query).split(/\s+/).filter(Boolean);
  if (terms.length === 0) return items;
  const whole = terms.join(' ');
  const found = items.filter((item) => {
    const words = normalize([item.label, item.hint, ...(item.words ?? [])].join(' '));
    return terms.every((term) => words.includes(term));
  });
  const starts = (item: PaletteItem) => {
    if (normalize(item.label).startsWith(whole)) return 0;
    return item.words?.some((word) => normalize(word).startsWith(whole)) ? 1 : 2;
  };
  return paletteGroups.flatMap((group) =>
    found
      .filter((item) => item.group === group)
      .map((item, index) => ({ item, index }))
      .sort((a, b) => starts(a.item) - starts(b.item) || a.index - b.index)
      .map(({ item }) => item),
  );
}

type Keys = Pick<KeyboardEvent, 'key' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>;

/** Ctrl+K, or Command+K on a Mac. A keydown without a key, as a browser sends when it fills a field, is none. */
export function isPaletteShortcut(event: Keys): boolean {
  const modifier = event.metaKey || event.ctrlKey;
  const alone = !event.altKey && !event.shiftKey;
  return modifier && alone && typeof event.key === 'string' && event.key.toLowerCase() === 'k';
}

/** Whether the browser runs on an Apple device, whose shortcut key is Command. */
export function isApplePlatform(platform: string | undefined): boolean {
  return /mac|iphone|ipad|ipod/i.test(platform ?? '');
}

/** The text that writes the shortcut as the keyboard of the person shows it. */
export function shortcutLabel(apple: boolean): 'shortcutApple' | 'shortcutOther' {
  return apple ? 'shortcutApple' : 'shortcutOther';
}
