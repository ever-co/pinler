// SPDX-License-Identifier: Apache-2.0
import { compose, type Feature, type SectionRoute } from '@ever-pinler/contract-feature';
import { expect, test } from 'vitest';
import { areaOf, partName, stepsTo } from './crumb.ts';

const screen = () => Promise.reject(new Error('not drawn here'));
const route = (section: string, below = ''): SectionRoute<'page'> => ({
  frame: 'workspace',
  section,
  path: `/projects/:project/${section}${below}`,
  title: 'page',
  screen,
});

const site: Feature = {
  id: 'site',
  labels: { en: { page: 'A page' } },
  routes: [route('audit-history'), route('audit-history', '/issues'), route('audit-history', '/pages/:place'), route('actions'), route('extra')],
  navigation: [
    { area: 'home', tab: 'actions', section: 'actions' },
    { area: 'health', tab: 'summary', section: 'audit-history' },
    { area: 'health', tab: 'issues', section: 'audit-history', path: '/issues' },
  ],
};
const { areas } = compose([site]);

const base = '/projects/example-shop';
const stepsAt = (section: string, below = '', shown = below) =>
  stepsTo(areas, base, {
    section,
    path: `/projects/:project/${section}${below}`,
    title: 'A page',
    address: `${base}/${section}${shown}`,
  });

test('a tab stands behind its area under the name it has in the row', () => {
  expect(stepsAt('audit-history', '/issues', '/issues?crawl=7')).toEqual([
    { name: 'Site health', href: `${base}/audit-history` },
    { name: 'Issues', href: `${base}/audit-history/issues?crawl=7` },
  ]);
});

test('a page below a tab stands there under its title', () => {
  expect(stepsAt('audit-history', '/pages/:place', '/pages/18')).toEqual([
    { name: 'Site health', href: `${base}/audit-history` },
    { name: 'A page', href: `${base}/audit-history/pages/18` },
  ]);
});

test('the page an area opens with is the area', () => {
  expect(stepsAt('audit-history')).toEqual([{ name: 'Site health', href: `${base}/audit-history` }]);
});

test('a page in no area stands behind the project', () => {
  expect(areaOf(areas, 'extra')).toBeUndefined();
  expect(areaOf(areas, undefined)).toBeUndefined();
  expect(stepsAt('extra')).toEqual([{ name: 'A page', href: `${base}/extra` }]);
});

test('a part is called by its area where it opens the area, and by its tab where it stands beside others', () => {
  expect(partName(areas, 'audit-history')).toBe('Site health');
  expect(partName(areas, 'actions')).toBe('Action plan');
  expect(partName(areas, 'extra')).toBeUndefined();
  expect(partName(areas, undefined)).toBeUndefined();
});
