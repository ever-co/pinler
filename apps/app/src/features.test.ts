// SPDX-License-Identifier: Apache-2.0
import { existsSync, readdirSync } from 'node:fs';
import { type Composition, compose, type Feature, withModules } from '@ever-pinler/contract-feature';
import { listPages } from '@ever-pinler/shell/page-list';
import { afterEach, expect, test, vi } from 'vitest';
import { features, readFeatures, readTestFeatures, standInsBeside } from './features.ts';

test('the features of a release build fit together', () => {
  const composition = compose(features);
  // Every module lane adds its feature here, so the test names only what these two bring.
  expect(composition.features.map(({ id }) => id)).toEqual(expect.arrayContaining(['projects', 'platform']));
  expect(composition.emptyWorkspace?.feature.id).toBe('projects');
  expect(composition.settingsSections.map(({ entry }) => entry.id)).toContain('modules');
  expect(composition.accountLinks.map(({ entry }) => entry.id)).toContain('settings');
});

test('every feature package is in the release, under the name of its folder', () => {
  const folder = new URL('../../../packages/features/', import.meta.url);
  // A folder without its description is what a switch of branches left behind.
  const isReleased = (name: string) => name !== 'fixture' && existsSync(new URL(`${name}/package.json`, folder));
  const packages = readdirSync(folder, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map(({ name }) => name)
    .filter(isReleased);
  expect(features.map(({ id }) => id).sort()).toEqual(packages.sort());
});

test('the platform leaves Settings when its module is off', () => {
  const left = withModules(compose(features), []);
  expect(left.features.map(({ id }) => id)).not.toContain('platform');
  expect(left.settingsSections.map(({ entry }) => entry.id)).not.toContain('modules');
  expect(left.accountLinks.map(({ entry }) => entry.id)).not.toContain('settings');
});

// The sections of the old product with the new ones, in the order of the menu. Written out, so a change of the positions
// shows here.
const sections = [
  'overview',
  'actions',
  'alerts',
  'reports',
  'agency-reports',
  'research',
  'runs',
  'briefs',
  'watchlist',
  'schedules',
  'saved-views',
  'visibility',
  'answer-cohorts',
  'site-data',
  'audit-history',
  'content',
  'mentions',
  'submissions',
  'press',
  'providers',
  'toolbox',
];

/** The sections the menu leads to, each once. */
const sectionsOf = ({ areas }: Composition) => [
  ...new Set(areas.flatMap(({ tabs }) => tabs.map(({ entry }) => entry.section))),
];

test('the features of a test build fit together', async () => {
  const composition = compose(await readTestFeatures());
  expect(sectionsOf(composition)).toEqual(sections);
  expect(composition.sidePanel?.feature.id).toBe('chat');
});

// The places a feature can fill. The fixture fills each, so the frame is proven before the features that will stand there.
const lists = [
  'routes',
  'areas',
  'accountLinks',
  'banners',
  'settingsSections',
  'overviewCards',
  'homeBlocks',
  'portfolioBlocks',
  'headingActions',
  'ownQuestions',
  'providerSections',
  'reportTools',
] as const;
const ones = ['sidePanel', 'signInScreen', 'emptyWorkspace'] as const;

test('a test build fills every place of the frame', async () => {
  const composition: Composition = compose(await readTestFeatures());
  for (const place of lists) expect(composition[place].length, place).toBeGreaterThan(0);
  for (const place of ones) expect(composition[place], place).toBeDefined();
  const frames = composition.routes.map(({ entry }) => `${entry.frame} ${'access' in entry ? entry.access : 'member'}`);
  expect(frames).toEqual(expect.arrayContaining(['workspace member', 'workspace account', 'bare public', 'report print']));
  const paths = composition.routes.map(({ entry }) => entry.path);
  expect(paths).toEqual(expect.arrayContaining(['/fixture/print/:id', '/fixture/shared/:id']));
});

const isOfTests = (id: string) => /^(?:fixture|gallery|words)(?:-|$)/.test(id);

test('a release build has nothing of the tests', () => {
  expect(features.map(({ id }) => id).filter(isOfTests)).toEqual([]);
  const addresses = listPages(compose(features)).pages.map(({ path }) => path);
  expect(addresses.filter((path) => /^\/(?:fixture|kit)(?:\/|$)/.test(path))).toEqual([]);
});

test('a stand-in steps aside for a feature of the release that takes its place', async () => {
  const { standInFeatures } = await import('@ever-pinler/feature-fixture');
  const keptBeside = (release: readonly Feature[]) => standInsBeside(release, standInFeatures).map(({ id }) => id);
  const placesOfReports = ['fixture-reports', 'fixture-saved-views', 'fixture-agency-reports'];
  const before = keptBeside(features.filter(({ id }) => id !== 'reports'));
  expect(before).toEqual(expect.arrayContaining(placesOfReports));
  expect(before).not.toContain('fixture-alerts');
  expect(before).not.toContain('fixture-panel');
  expect(keptBeside(features)).toEqual(before.filter((id) => !placesOfReports.includes(id)));
  const composition = compose([...features, ...standInsBeside(features, standInFeatures)]);
  expect(sectionsOf(composition)).toEqual(sections);
  expect(composition.sidePanel?.feature.id).toBe('chat');
});

afterEach(() => {
  vi.unstubAllEnvs();
});

test('a release build reads the release features and nothing else', async () => {
  vi.stubEnv('MODE', 'production');
  vi.stubEnv('DEV', false);
  vi.stubEnv('PROD', true);
  expect(await readFeatures()).toBe(features);
});

test('a test build reads the fixture and the kit beside the release', async () => {
  vi.stubEnv('MODE', 'fixture');
  const ids = (await readFeatures()).map(({ id }) => id);
  expect(ids).toEqual(expect.arrayContaining([...features.map(({ id }) => id), 'fixture', 'gallery']));
});
