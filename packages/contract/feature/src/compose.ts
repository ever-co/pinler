// SPDX-License-Identifier: Apache-2.0
import { changingPart, newProjectPath, preferencesPath, serverParts, settingsPath, startPaths } from './addresses.ts';
import type { PlacedArea } from './areas.ts';
import { areasOf, checkAreas } from './compose-areas.ts';
import type {
  AccountLink,
  Banner,
  EmptyWorkspace,
  Feature,
  HeadingAction,
  HomeBlock,
  OverviewCard,
  OwnQuestion,
  PortfolioBlock,
  ProviderSection,
  ReportTool,
  SettingsSection,
  SidePanel,
} from './feature.ts';
import {
  accountLinkOrder,
  areaOrder,
  bannerOrder,
  homeBlockOrder,
  homeSection,
  portfolioBlockOrder,
  sectionsBelowOthers,
} from './positions.ts';
import { refuse, type Take, takenNames } from './refuse.ts';
import type { FeatureRoute } from './routes.ts';
import { keysOfTheFrame, type SharedKey, sharedKeys } from './shared-keys.ts';

/** An entry with the feature it came from, which holds its labels and texts. */
export interface Placed<Entry> {
  feature: Feature;
  entry: Entry;
}

/** Everything the features bring, checked and in the order it is shown. */
export interface Composition {
  features: readonly Feature[];
  routes: readonly Placed<FeatureRoute>[];
  /** The menu of a project, with the tabs the features fill. */
  areas: readonly PlacedArea[];
  accountLinks: readonly Placed<AccountLink>[];
  banners: readonly Placed<Banner>[];
  settingsSections: readonly Placed<SettingsSection>[];
  overviewCards: readonly Placed<OverviewCard>[];
  homeBlocks: readonly Placed<HomeBlock>[];
  portfolioBlocks: readonly Placed<PortfolioBlock>[];
  ownQuestions: readonly Placed<OwnQuestion>[];
  providerSections: readonly Placed<ProviderSection>[];
  reportTools: readonly Placed<ReportTool>[];
  sidePanel?: Placed<SidePanel>;
  headingActions: readonly Placed<HeadingAction>[];
  signInScreen?: Placed<NonNullable<Feature['signInScreen']>>;
  emptyWorkspace?: Placed<EmptyWorkspace>;
  fragments: readonly string[];
}

// Typed as a record, so a member added to the contract must be added here too.
const knownMembers: Record<keyof Feature, true> = {
  id: true,
  needs: true,
  labels: true,
  texts: true,
  routes: true,
  navigation: true,
  accountLinks: true,
  banners: true,
  sidePanel: true,
  headingActions: true,
  settingsSections: true,
  overviewCards: true,
  homeBlocks: true,
  portfolioBlocks: true,
  ownQuestions: true,
  providerSections: true,
  reportTools: true,
  signInScreen: true,
  emptyWorkspace: true,
  fragments: true,
  sharedKeys: true,
};

/** A place for one feature only. The second feature that wants it is refused. */
function takenPlace(kind: string) {
  let owner: Feature | undefined;
  return (feature: Feature) => {
    if (owner) refuse(feature, `"${owner.id}" brings ${kind} already.`);
    owner = feature;
  };
}

/**
 * A link names a place on a page by the beginning of its id. Two features whose beginnings meet would both claim the
 * same place.
 */
function takenFragments(): Take {
  const owners: { prefix: string; feature: Feature }[] = [];
  return (prefix, feature) => {
    if (prefix === '') refuse(feature, 'a fragment prefix is empty.');
    const meets = (taken: string) => taken.startsWith(prefix) || prefix.startsWith(taken);
    const other = owners.find((owner) => owner.feature !== feature && meets(owner.prefix));
    if (other) refuse(feature, `the fragment prefix "${prefix}" meets "${other.prefix}" of "${other.feature.id}".`);
    owners.push({ prefix, feature });
  };
}

function checkLabels(feature: Feature) {
  const labels = new Map(Object.entries(feature.labels.en));
  const used = [
    ...(feature.routes ?? []).map((route) => route.title),
    ...(feature.accountLinks ?? []).map((link) => link.label),
    ...(feature.settingsSections ?? []).map((section) => section.label),
    ...(feature.ownQuestions ?? []).map((question) => question.label),
    ...(feature.headingActions ?? []).map((action) => action.label),
    feature.sidePanel?.label,
    feature.emptyWorkspace?.title,
  ];
  for (const label of used) {
    if (label !== undefined && !labels.get(label)) refuse(feature, `its labels have no "${label}".`);
  }
}

const plainPart = new RegExp(`^${changingPart}$`);
const namedPart = /^:\w+$/;
const optionalPart = /^:\w+\?$/;

/** A section or a settings section becomes one part of an address. */
function checkPart(feature: Feature, kind: string, name: string) {
  if (!plainPart.test(name)) refuse(feature, `${kind} "${name}" cannot be a part of an address.`);
}

const isBelowAnother = (section: string) => (sectionsBelowOthers as readonly string[]).includes(section);

// Two addresses that differ only in the name of a part answer the same requests.
const shapeOf = (path: string) => path.replace(/:\w+/g, ':');

const shapesOfTheFrame = new Set(startPaths.map(shapeOf));

const isAtOrBelow = (shape: string, start: string) => shape === start || shape.startsWith(`${start}/`);

function belongsToTheFrame(path: string) {
  const shape = shapeOf(path);
  const isOwnPage = [settingsPath, newProjectPath, preferencesPath].some((start) => isAtOrBelow(shape, start));
  return isOwnPage || shapesOfTheFrame.has(shape);
}

/** The server matches addresses by the list the build writes, so each part must be one it can describe. */
function checkAddress(feature: Feature, path: string) {
  if (!path.startsWith('/')) refuse(feature, `the address "${path}" must begin with a slash.`);
  const parts = path.slice(1).split('/');
  if (serverParts.includes(parts[0] ?? '')) refuse(feature, `the address "${path}" belongs to the server.`);
  if (belongsToTheFrame(path)) refuse(feature, `the address "${path}" belongs to the frame.`);
  for (const part of parts) {
    if (optionalPart.test(part)) {
      refuse(feature, `the address "${path}" has an optional part "${part}": declare it with the part and without.`);
    }
    const isReadable = plainPart.test(part) || namedPart.test(part);
    if (!isReadable) refuse(feature, `the address "${path}" has a part the server cannot read: "${part}".`);
  }
}

/** A page outside a project marks a section of its own feature, so the two come and go together. */
function checkMarks(feature: Feature, sections: ReadonlySet<string>) {
  for (const route of feature.routes ?? []) {
    if (route.section !== undefined || route.frame !== 'workspace') continue;
    const { marks } = route;
    if (marks === undefined || sections.has(marks)) continue;
    refuse(feature, `the page "${route.path}" marks "${marks}", and it has no such section.`);
  }
}

function checkRoutes(feature: Feature) {
  const sections = new Set<string>();
  for (const route of feature.routes ?? []) {
    checkAddress(feature, route.path);
    if (route.section === undefined) {
      const isInsideProject = route.path.startsWith('/projects/');
      if (isInsideProject) refuse(feature, `the address "${route.path}" is inside a project, so it needs a section.`);
      continue;
    }
    if (!isBelowAnother(route.section)) checkPart(feature, 'the section', route.section);
    const start = `/projects/:project/${route.section}`;
    const isBelow = route.path === start || route.path.startsWith(`${start}/`);
    if (!isBelow) refuse(feature, `the address "${route.path}" of a section must begin with "${start}".`);
    sections.add(route.section);
  }
  return sections;
}

/** A heading action opens a section of its own feature. */
function checkActions(feature: Feature, sections: ReadonlySet<string>) {
  for (const { section } of feature.headingActions ?? []) {
    if (!sections.has(section)) refuse(feature, `its heading action opens "${section}", and it has no such section.`);
  }
}

interface PanelTakers {
  takePanel: (feature: Feature) => void;
  takeSection: Take;
  takePath: Take;
}

/** The address of the side panel is one more section of a project, so no route may have it. */
function checkPanel(feature: Feature, { takePanel, takeSection, takePath }: PanelTakers) {
  const panel = feature.sidePanel;
  if (!panel) return;
  takePanel(feature);
  checkPart(feature, 'the section of the side panel', panel.section);
  if (panel.section === homeSection) refuse(feature, `the side panel cannot open at "${homeSection}".`);
  takeSection(panel.section, feature);
  takePath(shapeOf(`/projects/:project/${panel.section}`), feature);
}

function checkMembers(feature: Feature) {
  for (const member of Object.keys(feature)) {
    if (!Object.hasOwn(knownMembers, member)) refuse(feature, `the app has no place called "${member}".`);
  }
}

function checkKey(feature: Feature, key: SharedKey, take: Take) {
  if (!Object.hasOwn(sharedKeys, key)) refuse(feature, `there is no shared key "${key}".`);
  if (keysOfTheFrame.includes(key)) refuse(feature, `the shared key "${key}" belongs to the frame.`);
  take(key, feature);
}

/** The places with free positions. A position is taken once, so the order never depends on the order of features. */
interface Positioned {
  id: string;
  position: number;
}

function ordered(kind: string) {
  const takeId = takenNames(`the ${kind}`);
  const takePosition = takenNames(`the position of the ${kind}`);
  return (entries: readonly Positioned[] | undefined, feature: Feature) => {
    for (const { id, position } of entries ?? []) {
      takeId(id, feature);
      takePosition(String(position), feature);
    }
  };
}

/** The places with a closed list of ids. Each id is taken once. */
function listed(kind: string, ids: readonly string[], where: string) {
  const takeId = takenNames(kind);
  return (taken: readonly string[] | undefined, feature: Feature) => {
    for (const id of taken ?? []) {
      if (!ids.includes(id)) refuse(feature, `${where} "${id}".`);
      takeId(id, feature);
    }
  };
}

/** The entry of the one feature that fills a place for one. `checkAll` has refused a second one. */
function theOne<Entry>(features: readonly Feature[], pick: (feature: Feature) => Entry | undefined) {
  for (const feature of features) {
    const entry = pick(feature);
    if (entry !== undefined) return { feature, entry };
  }
  return undefined;
}

function all<Entry>(features: readonly Feature[], pick: (feature: Feature) => readonly Entry[] | undefined) {
  return features.flatMap((feature) => (pick(feature) ?? []).map((entry): Placed<Entry> => ({ feature, entry })));
}

function inOrder<Entry>(placed: Placed<Entry>[], position: (entry: Entry) => number) {
  return placed.sort((one, other) => position(one.entry) - position(other.entry));
}

/** Checks every feature alone and against those before it. The first mistake throws. */
function checkAll(features: readonly Feature[]) {
  const takeId = takenNames('the name');
  const takePath = takenNames('the address');
  const takeSection = takenNames('the section');
  const takeTab = takenNames('the tab');
  const takeLink = takenNames('the account link');
  const takeBanner = takenNames('the banner');
  const takeCatalogue = takenNames('the catalogue');
  const takeKey = takenNames('the shared key');
  const takeFragment = takenFragments();
  const takePanel = takenPlace('a side panel');
  const takeActions = listed('the heading action of the area', areaOrder, 'the menu has no area');
  const takeHomeBlocks = listed('the block of Home', homeBlockOrder, 'the page Home has no block');
  const takePortfolioBlocks = listed(
    'the block of all projects',
    portfolioBlockOrder,
    'the page of all projects has no block',
  );
  const takeSignIn = takenPlace('the sign-in screen');
  const takeEmpty = takenPlace('the view of an empty workspace');
  const takeSettings = ordered('settings section');
  const takeCard = ordered('overview card');
  const takeProviders = ordered('provider section');
  const takeTool = ordered('report tool');
  const takeQuestions = ordered('own question');
  const takeRequest = takenPlace('the question that takes the request of the start page');
  for (const feature of features) {
    takeId(feature.id, feature);
    checkMembers(feature);
    checkLabels(feature);
    const sections = checkRoutes(feature);
    for (const section of sections) takeSection(section, feature);
    checkPanel(feature, { takePanel, takeSection, takePath });
    if (feature.signInScreen) takeSignIn(feature);
    if (feature.emptyWorkspace) takeEmpty(feature);
    checkMarks(feature, sections);
    checkActions(feature, sections);
    takeActions(feature.headingActions?.map(({ area }) => area), feature);
    takeHomeBlocks(feature.homeBlocks?.map(({ id }) => id), feature);
    takePortfolioBlocks(feature.portfolioBlocks?.map(({ id }) => id), feature);
    for (const route of feature.routes ?? []) takePath(shapeOf(route.path), feature);
    checkAreas(feature, takeTab);
    for (const link of feature.accountLinks ?? []) {
      if (!accountLinkOrder.includes(link.id)) refuse(feature, `the account block has no place "${link.id}".`);
      takeLink(link.id, feature);
    }
    for (const banner of feature.banners ?? []) {
      if (!bannerOrder.includes(banner.id)) refuse(feature, `the top of the page has no place "${banner.id}".`);
      takeBanner(banner.id, feature);
    }
    for (const section of feature.settingsSections ?? []) checkPart(feature, 'the settings section', section.id);
    takeSettings(feature.settingsSections, feature);
    takeCard(feature.overviewCards, feature);
    takeProviders(feature.providerSections, feature);
    takeTool(feature.reportTools, feature);
    takeQuestions(feature.ownQuestions, feature);
    for (const question of feature.ownQuestions ?? []) if (question.takesRequest) takeRequest(feature);
    for (const texts of feature.texts ?? []) takeCatalogue(texts.id, feature);
    for (const prefix of feature.fragments ?? []) takeFragment(prefix, feature);
    for (const key of feature.sharedKeys ?? []) checkKey(feature, key, takeKey);
  }
}

/** Puts the features together. It throws, with the name of the feature, when two of them do not fit. */
export function compose(features: readonly Feature[]): Composition {
  checkAll(features);
  return {
    features,
    routes: all(features, (feature) => feature.routes),
    areas: areasOf(features),
    accountLinks: inOrder(all(features, (feature) => feature.accountLinks), ({ id }) => accountLinkOrder.indexOf(id)),
    banners: inOrder(all(features, (feature) => feature.banners), ({ id }) => bannerOrder.indexOf(id)),
    settingsSections: inOrder(all(features, (feature) => feature.settingsSections), ({ position }) => position),
    overviewCards: inOrder(all(features, (feature) => feature.overviewCards), ({ position }) => position),
    homeBlocks: inOrder(all(features, (feature) => feature.homeBlocks), ({ id }) => homeBlockOrder.indexOf(id)),
    portfolioBlocks: inOrder(
      all(features, (feature) => feature.portfolioBlocks),
      ({ id }) => portfolioBlockOrder.indexOf(id),
    ),
    ownQuestions: inOrder(all(features, (feature) => feature.ownQuestions), ({ position }) => position),
    providerSections: inOrder(all(features, (feature) => feature.providerSections), ({ position }) => position),
    reportTools: inOrder(all(features, (feature) => feature.reportTools), ({ position }) => position),
    sidePanel: theOne(features, (feature) => feature.sidePanel),
    headingActions: inOrder(all(features, (feature) => feature.headingActions), ({ area }) => areaOrder.indexOf(area)),
    signInScreen: theOne(features, (feature) => feature.signInScreen),
    emptyWorkspace: theOne(features, (feature) => feature.emptyWorkspace),
    fragments: features.flatMap((feature) => feature.fragments ?? []),
  };
}

/** What is left when only these modules are switched on. */
export function withModules(composition: Composition, modules: readonly string[]): Composition {
  const isOn = (feature: Feature) => (feature.needs ?? []).every((module) => modules.includes(module));
  return compose(composition.features.filter(isOn));
}

export function labelOf(feature: Feature, label: string): string {
  return feature.labels.en[label] ?? label;
}
