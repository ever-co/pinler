// SPDX-License-Identifier: Apache-2.0
// What the menu calls its groups, its areas and their tabs, with the words that find them in the search beside their
// names. A name changes here and in the list of the test, and nowhere else: ids, addresses, page titles and code keep
// neutral names of their own. An old name goes to `words`, so a person who looks for it still arrives.
import type { AreaGroup, AreaId, TabId } from '@ever-pinler/contract-feature';

interface Named {
  name: string;
  /** Other names people look for. */
  words?: readonly string[];
}

interface AreaTexts<Area extends AreaId> extends Named {
  /** One sentence: what a person finds there. */
  purpose: string;
  tabs: Readonly<Record<TabId<Area>, Named>>;
}

/** The first group stands without a label. */
const groupNames: Readonly<Record<Exclude<AreaGroup, 'start'>, string>> = {
  research: 'Research',
  people: 'People',
  reach: 'Reach',
  setup: 'Tools and set-up',
};

/** What the menu calls a group. */
export const groupName = (group: AreaGroup): string | undefined => (group === 'start' ? undefined : groupNames[group]);

export const areaTexts: { readonly [Area in AreaId]: AreaTexts<Area> } = {
  home: {
    name: 'Home',
    words: ['overview'],
    purpose: 'What needs you today, and the figures of the project.',
    tabs: {
      overview: { name: 'Overview' },
      turn: { name: 'Your turn' },
      calendar: { name: 'Calendar' },
      actions: { name: 'Action plan' },
    },
  },
  inbox: { name: 'Inbox', purpose: 'Conversations with people, all in one place.', tabs: {} },
  alerts: { name: 'Alerts', purpose: 'What changed or stopped since you looked last.', tabs: { alerts: { name: 'Alerts' } } },
  reports: {
    name: 'Reports',
    purpose: 'Reports to read, print or send.',
    tabs: {
      reports: { name: 'Reports' },
      agency: { name: 'Agency reports' },
      results: { name: 'Where results come from' },
    },
  },
  research: {
    name: 'Research',
    purpose: 'Questions about keywords, results and sites, asked once or on a schedule.',
    tabs: {
      new: { name: 'New research' },
      runs: { name: 'Run history' },
      briefs: { name: 'Briefs' },
      watchlist: { name: 'Watchlist' },
      schedules: { name: 'Schedules' },
      'saved-views': { name: 'Saved views' },
    },
  },
  keywords: { name: 'Keywords', purpose: 'The words people search for, in lists with your rankings.', tabs: {} },
  answers: {
    name: 'AI answers',
    words: ['visibility'],
    purpose: 'What answer engines say about you.',
    tabs: {
      overview: { name: 'Overview' },
      prompts: { name: 'Prompts' },
      share: { name: 'Share' },
      tone: { name: 'Tone' },
      answers: { name: 'Answers' },
      'cited-pages': { name: 'Cited pages' },
      engines: { name: 'Engines' },
      cost: { name: 'Cost' },
      settings: { name: 'Settings' },
      comparisons: { name: 'Answer comparisons' },
    },
  },
  visits: {
    name: 'Search and visits',
    purpose: 'Search positions, site visits and the reach of social posts.',
    tabs: {
      performance: { name: 'Search performance' },
      next: { name: 'What to do next' },
      indexing: { name: 'Indexing' },
      visits: { name: 'Visits' },
      social: {
        name: 'Social',
        words: ['followers', 'social media', 'engagement', 'competitors', 'X', 'Instagram', 'TikTok', 'YouTube', 'Facebook', 'LinkedIn', 'Treg'],
      },
      sources: { name: 'Sources' },
    },
  },
  health: {
    name: 'Site health',
    words: ['audit history'],
    purpose: 'What Pinler found when it read your site, and what to fix first.',
    tabs: {
      summary: { name: 'Health' },
      issues: { name: 'Issues' },
      pages: { name: 'Pages' },
      history: { name: 'History' },
    },
  },
  competitors: { name: 'Competitors', purpose: 'Who ranks beside you, and what changed on their pages.', tabs: {} },
  local: { name: 'Local', purpose: 'Where your places stand on the map.', tabs: {} },
  people: { name: 'People', purpose: 'The people and companies you know, and where they come from.', tabs: {} },
  segments: { name: 'Segments', purpose: 'Groups of people who have something in common.', tabs: {} },
  audiences: { name: 'Audiences', purpose: 'People who asked to hear from you.', tabs: {} },
  signals: { name: 'Signals', purpose: 'Signs that somebody may need what you offer.', tabs: {} },
  campaigns: { name: 'Campaigns', purpose: 'Messages to a group of people, step by step.', tabs: {} },
  automation: {
    name: 'Automation',
    purpose: 'What works by itself, and what it did.',
    tabs: {
      running: { name: 'Running' },
      automations: { name: 'Automations' },
      assistants: { name: 'Assistants' },
      history: { name: 'History' },
    },
  },
  content: {
    name: 'Content',
    purpose: 'Articles, from the plan to the published page.',
    tabs: { content: { name: 'Content' } },
  },
  mentions: {
    name: 'Mentions',
    purpose: 'Pages that could name you, and what you wrote to them.',
    tabs: { mentions: { name: 'Mentions' } },
  },
  submissions: {
    name: 'Submissions',
    purpose: 'Directories and lists where you can be found.',
    tabs: {
      submissions: { name: 'Submissions' },
      profile: { name: 'Product profile' },
      local: { name: 'Local listings' },
    },
  },
  press: { name: 'Press', purpose: 'Press releases, and where they went.', tabs: { press: { name: 'Press' } } },
  ads: { name: 'Ads', purpose: 'What you pay for, beside what comes by itself.', tabs: {} },
  delivery: { name: 'Delivery', purpose: 'Whether your mail arrives, and who must never get any.', tabs: {} },
  connections: {
    name: 'Connections',
    words: ['providers'],
    purpose: 'The accounts and services Pinler may use.',
    tabs: { connections: { name: 'Connections' } },
  },
  toolbox: {
    name: 'Toolbox',
    purpose: 'Single tools for one job, each with its price.',
    tabs: {
      find: { name: 'Find' },
      runs: { name: 'Runs' },
      connections: { name: 'Connections' },
      settings: { name: 'Budget and people search' },
    },
  },
  'project-settings': {
    name: 'Project settings',
    purpose: 'The goals and facts of the project, and which parts it uses.',
    tabs: {
      goals: { name: 'Goals and facts' },
      approvals: { name: 'Approvals' },
      sender: { name: 'Sender' },
      parts: { name: 'Parts' },
    },
  },
};

/** What a tab is called. */
export function tabName<Area extends AreaId>(area: Area, tab: TabId<Area>): string {
  const { tabs }: AreaTexts<Area> = areaTexts[area];
  return tabs[tab].name;
}
