// SPDX-License-Identifier: Apache-2.0
import type { IconName } from '@ever-pinler/kit-ui';
import type { Texts } from '@ever-pinler/runtime-strings';
import type { JSX } from '@solidjs/web';
import type { AreaEntry } from './areas.ts';
import type { Condition } from './condition.ts';
import type { AccountLinkId, AreaId, BannerId, HomeBlockId, PortfolioBlockId } from './positions.ts';
import type { SectionProps, SidePanelProps, SignInProps } from './props.ts';
import type { FeatureRoute } from './routes.ts';
import type { SharedKey } from './shared-keys.ts';

/** Fetches a screen when it is needed: `() => import('./runs.tsx')`. The component is the default export. */
export type Load<Props> = () => Promise<{ default: (props: Props) => JSX.Element }>;

/** A link in the menu at the foot of the sidebar. */
export interface AccountLink<Label extends string = string> {
  id: AccountLinkId;
  label: Label;
  icon: IconName;
  to: string;
  when?: Condition;
}

/** A notice above every page of the workspace. */
export interface Banner {
  id: BannerId;
  when?: Condition;
  view: Load<object>;
}

/** The one panel that can stand beside the content. */
export interface SidePanel<Label extends string = string> {
  label: Label;
  icon: IconName;
  /** The id the view gives its outer element. */
  elementId: string;
  /** The section whose address opens the panel over the overview. */
  section: string;
  view: Load<SidePanelProps>;
}

/** The action beside the heading on the pages of one area. It opens a section and is not shown there. */
export interface HeadingAction<Label extends string = string> {
  area: AreaId;
  section: string;
  label: Label;
  icon: IconName;
}

export interface SettingsSection<Label extends string = string> {
  /** The last part of its address: `/settings/<id>`. */
  id: string;
  label: Label;
  position: number;
  when?: Condition;
  view: Load<object>;
}

/** What a card on the overview is given: where it stands, and the period the page is about. */
export interface OverviewCardProps extends SectionProps {
  /** How many days up to now. */
  days: number;
}

export interface OverviewCard {
  id: string;
  position: number;
  when?: Condition;
  view: Load<OverviewCardProps>;
}

/** A part of Home. Each loads alone and fails alone. */
export interface HomeBlock {
  id: HomeBlockId;
  when?: Condition;
  view: Load<SectionProps>;
}

/** The same for the page of all projects. */
export interface PortfolioBlock {
  id: PortfolioBlockId;
  when?: Condition;
  view: Load<object>;
}

/** What the answer to a question Pinler answers itself is given. */
export interface OwnAnswerProps extends SectionProps {
  /** What a person typed on the start page, when this answer stands in for the model that would have taken it. */
  request?: string;
  /** Called when a person follows a link of the answer: a chat that hides the page makes way for it. */
  onFollow: () => void;
}

/**
 * A question Pinler answers itself: from what the project holds, without a language model. The chat lists what every
 * feature brings and draws the answer in the conversation, with a model and without one.
 */
export interface OwnQuestion<Label extends string = string> {
  id: string;
  /** The question, as a person would click it. */
  label: Label;
  position: number;
  when?: Condition;
  /** It also takes what was typed on the start page while no model can answer. One question of a build does. */
  takesRequest?: boolean;
  /**
   * The answer: paragraphs, and lists whose rows hold a link, a `small` line and a button. The chat gives them their
   * look. Whatever costs money shows its price and waits for a yes.
   */
  view: Load<OwnAnswerProps>;
}

export interface ProviderSection {
  id: string;
  position: number;
  when?: Condition;
  view: Load<object>;
}

/** What a report shows now, by the names the API has for it. */
export type ReportSettings = Readonly<Record<string, string | number>>;

/** What a report tells the views beside it, such as the one that keeps its settings under a name. */
export interface ReportToolProps extends SectionProps {
  /** The report, by its section. */
  report: string;
  settings: ReportSettings;
  /** The settings kept elsewhere that the address asks for, by the id of what keeps them. */
  view: string | undefined;
  /** Shows the report with the settings of `view`. */
  onOpen: (settings: ReportSettings) => void;
}

/** A view beside the settings of every report that lets others keep them. */
export interface ReportTool {
  id: string;
  position: number;
  when?: Condition;
  view: Load<ReportToolProps>;
}

/** Shown at the start of a workspace without a project, and for the project id `new`. */
export interface EmptyWorkspace<Label extends string = string> {
  title: Label;
  view: Load<object>;
}

export interface Feature<Label extends string = string> {
  id: string;
  /** The server modules it works with. When one is switched off, the whole feature is gone. */
  needs?: readonly string[];
  /** Titles and labels. They are there before anything else of the feature is fetched. */
  labels: { en: Readonly<Record<Label, string>> };
  /** The other texts of the feature, fetched together with the first of its screens. */
  texts?: readonly Pick<Texts, 'id' | 'load'>[];
  routes?: readonly FeatureRoute<Label>[];
  /**
   * The tabs the feature puts into the areas of a project. Each names its area, its tab there and the section whose
   * page it opens, with the path below the section and what the tab keeps of the open address where it has them.
   */
  navigation?: readonly AreaEntry[];
  accountLinks?: readonly AccountLink<Label>[];
  banners?: readonly Banner[];
  sidePanel?: SidePanel<Label>;
  /** One for each area. A feature can bring the same action to several. */
  headingActions?: readonly HeadingAction<Label>[];
  settingsSections?: readonly SettingsSection<Label>[];
  overviewCards?: readonly OverviewCard[];
  homeBlocks?: readonly HomeBlock[];
  portfolioBlocks?: readonly PortfolioBlock[];
  ownQuestions?: readonly OwnQuestion<Label>[];
  providerSections?: readonly ProviderSection[];
  reportTools?: readonly ReportTool[];
  signInScreen?: Load<SignInProps>;
  emptyWorkspace?: EmptyWorkspace<Label>;
  /**
   * The beginnings of ids a link may name after `#` on pages of this feature. An id inside the beginning of another
   * feature is covered by that feature, also when this one draws it on that feature's page, and is not declared again.
   */
  fragments?: readonly string[];
  /** The shared cache keys this feature owns. */
  sharedKeys?: readonly SharedKey[];
}

/** Declares a feature. A label that is not among its labels is a type error here. */
export function defineFeature<const Labels extends Readonly<Record<string, string>>>(
  feature: Feature<NoInfer<keyof Labels & string>> & { labels: { en: Labels } },
): Feature {
  return feature;
}
