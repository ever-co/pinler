// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { addAppHref, everAppRows, everApps } from './ever-apps.ts';

const links = {
  platform: 'https://app-dev.ever.example/',
  works: 'https://works.example.com',
  teams: 'javascript:alert(1)',
  rec: 'https://user@rec.example.com',
  unknown: 'https://unknown.example.com',
};

test('the list keeps the order of every Ever app, with this app last', () => {
  expect(everApps.map((app) => app.id)).toEqual(['platform', 'works', 'teams', 'gauzy', 'rec', 'traduora', 'demand', 'tech', 'pinler']);
});

test('an installation that names no Ever app shows no launcher', () => {
  expect(everAppRows(undefined)).toBeUndefined();
  expect(everAppRows({})).toBeUndefined();
  expect(everAppRows({ teams: 'ftp://teams.example.com' })).toBeUndefined();
});

test('only the apps with a web address are listed, and this app is here without a link', () => {
  const rows = everAppRows(links) ?? [];
  expect(rows.map((row) => [row.id, row.href, row.current])).toEqual([
    ['platform', 'https://app-dev.ever.example/', false],
    ['works', 'https://works.example.com', false],
    ['pinler', undefined, true],
  ]);
});

test('"Add" opens adding an app in Ever Platform, and is not there without it', () => {
  expect(addAppHref(links)).toBe('https://app-dev.ever.example/apps?add=app');
  expect(addAppHref({ works: 'https://works.example.com' })).toBeUndefined();
  expect(addAppHref(undefined)).toBeUndefined();
});
