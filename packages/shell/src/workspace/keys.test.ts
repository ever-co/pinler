// SPDX-License-Identifier: Apache-2.0
import { type AreaEntry, compose, type Feature, type SectionRoute } from '@ever-pinler/contract-feature';
import { expect, test } from 'vitest';
import { createKeyReader, keyPlaces, singleKey } from './keys.ts';

const press = (key: string, more: Partial<KeyboardEvent> = {}) =>
  singleKey({
    key,
    code: '',
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    repeat: false,
    isComposing: false,
    defaultPrevented: false,
    ...more,
  });

test('one letter alone is a single key, and with Ctrl, Command or Alt it is none', () => {
  expect(press('g')).toBe('g');
  expect(press('G')).toBe('g');
  expect(press('?')).toBe('?');
  expect(press('Enter')).toBe('Enter');
  for (const held of ['ctrlKey', 'metaKey', 'altKey'] as const) expect(press('g', { [held]: true })).toBeUndefined();
  for (const other of ['Tab', 'Escape', ' ', '1', '/', 'ArrowDown']) expect(press(other)).toBeUndefined();
});

test('a key that is held down, already used or part of a word being composed does nothing', () => {
  for (const state of ['repeat', 'defaultPrevented', 'isComposing'] as const) expect(press('j', { [state]: true })).toBeUndefined();
});

test('a keyboard of another script uses the letter at the same place', () => {
  expect(press('п', { code: 'KeyG' })).toBe('g');
  expect(press('о', { code: 'KeyJ' })).toBe('j');
  // A Latin keyboard with another order goes by what is written on the key.
  expect(press('a', { code: 'KeyQ' })).toBe('a');
});

test('the letter after "g" is a place and never a key of the row, whether the place is there or not', () => {
  const read = createKeyReader();
  for (const letter of ['a', 'e', 's', 'j', 'k', 'x']) {
    expect(read('g', 1000)).toEqual({ asks: 'wait' });
    expect(read(letter, 1400), letter).toEqual({ asks: 'place', letter });
  }
  // The same letter without a "g" just before it.
  expect(read('a', 1500)).toEqual({ asks: 'row', key: 'a' });
  expect(read('j', 1600)).toEqual({ asks: 'next' });
  expect(read('g', 2000)).toEqual({ asks: 'wait' });
  expect(read('e', 3500)).toEqual({ asks: 'row', key: 'e' });
});

test('"g" twice waits again, and Enter after it is the Enter of the row', () => {
  const read = createKeyReader();
  read('g', 1000);
  expect(read('g', 2000)).toEqual({ asks: 'wait' });
  expect(read('h', 3000)).toEqual({ asks: 'place', letter: 'h' });
  read('g', 4000);
  expect(read('Enter', 4100)).toEqual({ asks: 'row', key: 'Enter' });
  read('g', 5000);
  expect(read('?', 5100)).toEqual({ asks: 'keys' });
});

const screen = () => Promise.reject(new Error('not drawn here'));
const named = (id: string, ...entries: AreaEntry[]): Feature => ({
  id,
  labels: { en: { [id]: id } },
  routes: entries.map(
    ({ section }): SectionRoute => ({ frame: 'workspace', section, path: `/projects/:project/${section}`, title: id, screen }),
  ),
  navigation: entries,
});

test('an area has its letter while a feature fills it, in the order of the menu', () => {
  const { areas } = compose([
    named('research', { area: 'research', tab: 'new', section: 'research' }),
    named('alerts', { area: 'alerts', tab: 'alerts', section: 'alerts' }),
    named('press', { area: 'press', tab: 'press', section: 'press' }),
    named('overview', { area: 'home', tab: 'overview', section: 'overview' }),
  ]);
  expect(keyPlaces(areas)).toEqual([
    { letter: 'h', name: 'Home', address: '/overview' },
    { letter: 'a', name: 'Alerts', address: '/alerts' },
    { letter: 'r', name: 'Research', address: '/research' },
  ]);
});

test('Your turn has a letter of its own once its page is there', () => {
  const { areas } = compose([
    named('overview', { area: 'home', tab: 'overview', section: 'overview' }),
    named('turns', { area: 'home', tab: 'turn', section: 'overview/turn' }),
  ]);
  expect(keyPlaces(areas).map(({ letter, address }) => [letter, address])).toEqual([
    ['h', '/overview'],
    ['t', '/overview/turn'],
  ]);
});
