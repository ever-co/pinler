// SPDX-License-Identifier: Apache-2.0
// What a feature tells the app about itself. This file is data and pure functions, so tools and tests read it without
// drawing anything. What a screen needs while it is drawn is in `./view`.
export { changingPart, preferencesPath, settingsPath, startPaths } from './addresses.ts';
export { type AreaEntry, areasFor, type PlacedArea, type PlacedTab } from './areas.ts';
export { allows, type Condition, mayChange, missingRole, type Viewer } from './condition.ts';
export { type Composition, compose, labelOf, type Placed, withModules } from './compose.ts';
export {
  type AccountLink,
  type Banner,
  defineFeature,
  type EmptyWorkspace,
  type Feature,
  type HeadingAction,
  type HomeBlock,
  type Load,
  type OverviewCard,
  type OverviewCardProps,
  type OwnAnswerProps,
  type OwnQuestion,
  type PortfolioBlock,
  type ProviderSection,
  type ReportSettings,
  type ReportTool,
  type ReportToolProps,
  type SettingsSection,
  type SidePanel,
} from './feature.ts';
export {
  type AccountLinkId,
  accountLinkOrder,
  type AreaGroup,
  type AreaId,
  areaGroups,
  areaOrder,
  type BannerId,
  bannerOrder,
  type HomeBlockId,
  homeBlockOrder,
  homeSection,
  moduleAreas,
  type PortfolioBlockId,
  portfolioBlockOrder,
  type TabId,
  type TabPlace,
  tabOrder,
  tabsUnderMore,
} from './positions.ts';
export type { PanelPlace, SectionProps, SidePanelProps, SignInProps } from './props.ts';
export type { BareRoute, FeatureRoute, PageRoute, SectionRoute } from './routes.ts';
export { type SharedKey, sharedKeys } from './shared-keys.ts';
