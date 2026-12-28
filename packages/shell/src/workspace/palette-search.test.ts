// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import {
  filterPalette,
  isApplePlatform,
  isPaletteShortcut,
  normalize,
  type PaletteItem,
  shortcutLabel,
} from './palette-search.ts';

const items: PaletteItem[] = [
  { id: 'overview', group: 'sections', label: 'Overview', hint: 'Harbor Cafe', href: '/projects/harbor-cafe/overview' },
  { id: 'alerts', group: 'sections', label: 'Alerts', hint: 'Harbor Cafe', href: '/projects/harbor-cafe/alerts' },
  { id: 'harbor', group: 'projects', label: 'Harbor Cafe', href: '/projects/harbor-cafe/overview' },
  { id: 'cafe', group: 'projects', label: 'Café Lumière', href: '/projects/cafe-lumiere/overview' },
  { id: 'settings', group: 'workspace', label: 'Settings', href: '/settings' },
  { id: 'new', group: 'create', label: 'New project', href: '/projects/new' },
];

test('a search without words keeps every entry in its order', () => {
  expect(filterPalette(items, '  ')).toBe(items);
});

test('an entry holds every word in its label or its hint, and accents do not count', () => {
  expect(filterPalette(items, 'harbor al').map(({ id }) => id)).toEqual(['alerts']);
  expect(filterPalette(items, 'LUMIERE').map(({ id }) => id)).toEqual(['cafe']);
  expect(normalize('Café Lumière')).toBe('cafe lumiere');
});

test('in a group, a label that starts with the search comes first', () => {
  expect(filterPalette(items, 'cafe').map(({ id }) => id)).toEqual(['overview', 'alerts', 'cafe', 'harbor']);
});

test('an old name finds its page after the ones that start with it, and is not shown', () => {
  const pages: PaletteItem[] = [
    { id: 'answers', group: 'sections', label: 'AI answers', words: ['visibility', 'Overview'], href: '/a' },
    { id: 'home', group: 'sections', label: 'Home', words: ['overview'], href: '/h' },
    { id: 'share', group: 'sections', label: 'Visibility of a brand', href: '/v' },
    { id: 'next', group: 'sections', label: 'What to do next', hint: 'Visibility', href: '/n' },
  ];
  expect(filterPalette(pages, 'visibility').map(({ id }) => id)).toEqual(['share', 'answers', 'next']);
  expect(filterPalette(pages, 'over').map(({ id }) => id)).toEqual(['answers', 'home']);
});

test('Ctrl+K and Command+K open the palette, and nothing else does', () => {
  const keys = { key: 'k', metaKey: false, ctrlKey: false, altKey: false, shiftKey: false };
  expect(isPaletteShortcut({ ...keys, ctrlKey: true })).toBe(true);
  expect(isPaletteShortcut({ ...keys, metaKey: true, key: 'K' })).toBe(true);
  expect(isPaletteShortcut(keys)).toBe(false);
  expect(isPaletteShortcut({ ...keys, ctrlKey: true, shiftKey: true })).toBe(false);
  expect(isPaletteShortcut({ ...keys, ctrlKey: true, key: undefined as unknown as string })).toBe(false);
});

test('the shortcut is written as the keyboard of the person shows it', () => {
  expect(shortcutLabel(isApplePlatform('MacIntel'))).toBe('shortcutApple');
  expect(shortcutLabel(isApplePlatform('Win32'))).toBe('shortcutOther');
  expect(isApplePlatform(undefined)).toBe(false);
});
