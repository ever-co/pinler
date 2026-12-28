// SPDX-License-Identifier: Apache-2.0
import type { Module } from '@ever-pinler/runtime-api-client/platform';
import { expect, test } from 'vitest';
import { inMenuOrder } from './module-groups.ts';

const named = (id: string): Module => ({ id, title: id, summary: '', version: '0.1.0', phase: 'stable', on: true, lock: null });

// As the server lists them: in the order it puts them together.
const ofTheServer = [
  'audits',
  'chat',
  'connections',
  'content',
  'identity',
  'mentions',
  'overview',
  'platform',
  'projects',
  'reports',
  'research',
  'usage',
  'visibility',
  'site-data',
  'submissions',
  'toolbox',
  'alerts',
];

test('the modules stand in the groups of the menu, each one once, and what fills no area comes last', () => {
  const groups = inMenuOrder(ofTheServer.map(named));
  expect(groups.map(({ id, modules }) => [id, ...modules.map((module) => module.id)])).toEqual([
    ['start', 'overview', 'alerts', 'reports'],
    ['research', 'research', 'visibility', 'site-data', 'audits'],
    ['reach', 'content', 'mentions', 'submissions'],
    ['setup', 'connections', 'toolbox', 'platform'],
    ['behind', 'chat', 'identity', 'projects', 'usage'],
  ]);
  expect(groups.flatMap(({ modules }) => modules)).toHaveLength(ofTheServer.length);
});

test('a group without a module is left out', () => {
  expect(inMenuOrder([named('content')]).map(({ id }) => id)).toEqual(['reach']);
  expect(inMenuOrder([])).toEqual([]);
});
