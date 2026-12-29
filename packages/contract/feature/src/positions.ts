// SPDX-License-Identifier: Apache-2.0
// The order people know. A feature names its place and never a number, so the order stays the same whichever features
// are there. A new place is added here.

/**
 * The areas of a project in the order of the menu, in their groups. The first group has no label. An area nobody fills
 * is not drawn. `contracts/areas/areas.json` holds the same ids for the server.
 */
export const areaGroups = [
  { id: 'start', areas: ['home', 'inbox', 'alerts', 'reports'] },
  { id: 'research', areas: ['research', 'keywords', 'answers', 'visits', 'health', 'competitors', 'local'] },
  { id: 'people', areas: ['people', 'segments', 'audiences', 'signals'] },
  { id: 'reach', areas: ['campaigns', 'automation', 'content', 'mentions', 'submissions', 'press', 'ads'] },
  { id: 'setup', areas: ['delivery', 'connections', 'toolbox', 'project-settings'] },
] as const;
export type AreaGroup = (typeof areaGroups)[number]['id'];
export type AreaId = (typeof areaGroups)[number]['areas'][number];
export const areaOrder: readonly AreaId[] = areaGroups.flatMap((group): readonly AreaId[] => group.areas);

/** The tabs of each area in their order. An area without tabs waits for the feature that names its pages. */
export const tabOrder = {
  home: ['overview', 'turn', 'calendar', 'actions'],
  inbox: [],
  alerts: ['alerts'],
  reports: ['reports', 'agency', 'results'],
  research: ['new', 'runs', 'briefs', 'watchlist', 'schedules', 'saved-views'],
  keywords: [],
  answers: ['overview', 'prompts', 'share', 'tone', 'answers', 'cited-pages', 'engines', 'cost', 'settings', 'comparisons'],
  visits: ['performance', 'next', 'indexing', 'visits', 'social', 'sources'],
  health: ['summary', 'issues', 'pages', 'history'],
  competitors: [],
  local: [],
  people: [],
  segments: [],
  audiences: [],
  signals: [],
  campaigns: [],
  automation: ['running', 'automations', 'assistants', 'history'],
  content: ['content'],
  mentions: ['mentions'],
  submissions: ['submissions', 'profile', 'local'],
  press: ['press'],
  ads: [],
  delivery: [],
  connections: ['connections'],
  toolbox: ['find', 'runs', 'connections', 'settings'],
  'project-settings': ['goals', 'approvals', 'sender', 'parts'],
} as const satisfies Record<AreaId, readonly string[]>;
export type TabId<Area extends AreaId = AreaId> = (typeof tabOrder)[Area][number];
/** A tab, by its area and its own id. */
export type TabPlace = { readonly [Area in AreaId]: { area: Area; tab: TabId<Area> } }[AreaId];

/** The tabs that stand in the menu "More" at the end of the row: at most seven stand in the row itself. */
export const tabsUnderMore = {
  answers: ['engines', 'cost', 'settings', 'comparisons'],
} as const satisfies { readonly [Area in AreaId]?: readonly TabId<Area>[] };

/**
 * Pages below the section of another feature. Each is a section of its own, so that its feature can come and go alone.
 * Only these ids have two parts.
 */
export const sectionsBelowOthers = [
  'overview/turn',
  'overview/calendar',
  'reports/results',
  'settings/approvals',
  'settings/sender',
  'settings/parts',
] as const;

/**
 * The area each module of the server counts to where modules are listed. One that fills several areas stands in its main
 * one. A module that fills none works behind every page and is not named here.
 */
export const moduleAreas = {
  overview: 'home',
  alerts: 'alerts',
  reports: 'reports',
  research: 'research',
  visibility: 'answers',
  'site-data': 'visits',
  audits: 'health',
  content: 'content',
  mentions: 'mentions',
  submissions: 'submissions',
  connections: 'connections',
  toolbox: 'toolbox',
  platform: 'project-settings',
} as const satisfies Record<string, AreaId>;

/** The section an address without one opens. */
export const homeSection = 'overview';

/** The blocks of Home, from the top. */
export const homeBlockOrder = ['start', 'steps', 'goal', 'turns', 'running', 'figures'] as const;
export type HomeBlockId = (typeof homeBlockOrder)[number];

/** The blocks other features put on the page of all projects. */
export const portfolioBlockOrder = ['turns'] as const;
export type PortfolioBlockId = (typeof portfolioBlockOrder)[number];

/** The links of the menu at the foot of the sidebar. */
export const accountLinkOrder = ['all-projects', 'people', 'usage', 'providers', 'sign-in', 'integration-keys', 'team', 'settings'] as const;
export type AccountLinkId = (typeof accountLinkOrder)[number];

export const bannerOrder = ['visitor', 'demo'] as const;
export type BannerId = (typeof bannerOrder)[number];
