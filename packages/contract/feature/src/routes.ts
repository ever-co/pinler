// SPDX-License-Identifier: Apache-2.0
import type { Condition } from './condition.ts';
import type { Load } from './feature.ts';
import type { TabId } from './positions.ts';
import type { SectionProps } from './props.ts';

interface RouteBase<Label extends string> {
  /** The whole address, with `:name` for a part that changes. */
  path: string;
  /** The heading of the page. */
  title: Label;
  when?: Condition;
}

/** A page inside a project: `/projects/:project/<section>`, or an address below it. */
export interface SectionRoute<Label extends string = string> extends RouteBase<Label> {
  frame: 'workspace';
  section: string;
  /** The tab that counts as open on a page below the tabs, as the page of one crawl marks the history. */
  marks?: TabId;
  screen: Load<SectionProps>;
}

/** A page of the workspace or of the account, inside the frame. */
export interface PageRoute<Label extends string = string> extends RouteBase<Label> {
  frame: 'workspace';
  section?: undefined;
  /** `account` pages are for people with an account. Anyone else who is signed in is sent to the start. */
  access: 'member' | 'account';
  /** `first` shows the menu of the first project around the page. `none` waits for no project. */
  project: 'first' | 'none';
  /** The section of its feature whose area counts as open in the menu. */
  marks?: string;
  screen: Load<object>;
}

/** A page that draws everything itself, or a page made for print. */
export interface BareRoute<Label extends string = string> extends RouteBase<Label> {
  frame: 'bare' | 'report';
  section?: undefined;
  /** `print` needs a session and shows the sign-in screen without one. `public` needs none. */
  access: 'public' | 'print';
  screen: Load<object>;
}

export type FeatureRoute<Label extends string = string> = SectionRoute<Label> | PageRoute<Label> | BareRoute<Label>;
