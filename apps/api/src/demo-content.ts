// Invented companies, questions, answers and web pages for the demonstration workspaces. Every site uses the reserved
// .example domain, so no link in the demo points at a real business.

export type Stage = 'absent' | 'mentioned' | 'cited';

export interface Engine { name: string; model?: string }
export const engines: Engine[] = [
  { name: 'Chat assistant', model: 'general-2026-10' },
  { name: 'Answer engine' },
  { name: 'Search overview' },
];

export interface BuyerQuestion {
  prompt: string;
  ownPage: string;
  answers: Record<Stage, string>;
  sources: string[];
}

export interface PageVersion {
  title: string;
  description?: string;
  headings: string[];
  body: string;
  links: string[];
  structuredData?: string;
  robots?: string;
}
// One entry per audit: the site as it was served at that time.
export type SitePage = { path: string; versions: PageVersion[] };

export interface DemoProject {
  key: string;
  name: string;
  domain: string;
  market: string;
  language: string;
  brand: string;
  competitors: string[];
  questions: BuyerQuestion[];
  // Weeks of answer samples, one per engine and question each week, ending a few days ago.
  weeks: number;
  firstSampleDaysAgo: number;
  // For each engine, the week from which the brand is named, then cited. Beyond the last week means never.
  mentionedFrom: number[];
  citedFrom: number[];
  pages: SitePage[];
  auditDaysAgo: number[];
}

const trailheadPages: SitePage[] = [
  {
    path: '/',
    versions: [0, 1, 2].map(() => ({
      title: 'Trailhead Gear | Lightweight tents, boots and sleep systems',
      description: 'Backpacking gear tested on long trails: ultralight tents, wide-fit hiking boots and sleeping bags with honest ratings.',
      headings: ['Gear for long days on the trail'],
      body: 'Trailhead Gear designs lightweight shelters, footwear and sleep systems for backpackers who walk far.',
      links: ['/tents', '/boots', '/guides/sleeping-bag-ratings', '/about'],
    })),
  },
  {
    path: '/tents',
    versions: [
      { title: 'Tents | Trailhead Gear', headings: ['Backpacking tents'], body: 'Freestanding and trekking-pole tents for one to three people.', links: ['/tents/ultralight-2p', '/'] },
      { title: 'Tents | Trailhead Gear', description: 'Freestanding and trekking-pole tents for one to three people, from 900 g.',
        headings: ['Backpacking tents'], body: 'Freestanding and trekking-pole tents for one to three people.', links: ['/tents/ultralight-2p', '/'] },
      { title: 'Backpacking tents for one to three people | Trailhead Gear', description: 'Freestanding and trekking-pole tents for one to three people, from 900 g.',
        headings: ['Backpacking tents'], body: 'Freestanding and trekking-pole tents for one to three people. Compare weight, floor area and setup time.', links: ['/tents/ultralight-2p', '/'] },
    ],
  },
  {
    path: '/tents/ultralight-2p',
    versions: [
      { title: 'Ultralight 2P tent | Trailhead Gear', description: 'A two-person tent that weighs 1.2 kg and pitches in three minutes.',
        headings: ['Ultralight 2P'], body: 'Two doors, two vestibules and a 2.6 m² floor. Packed weight 1.2 kg.', links: ['/tents', '/'],
        structuredData: '{"@context":"https://schema.org","@type":"Product","name":"Ultralight 2P",}' },
      { title: 'Ultralight 2P tent | Trailhead Gear', description: 'A two-person tent that weighs 1.2 kg and pitches in three minutes.',
        headings: ['Ultralight 2P'], body: 'Two doors, two vestibules and a 2.6 m² floor. Packed weight 1.2 kg.', links: ['/tents', '/'],
        structuredData: '{"@context":"https://schema.org","@type":"Product","name":"Ultralight 2P",}' },
      { title: 'Ultralight 2P tent | Trailhead Gear', description: 'A two-person tent that weighs 1.2 kg and pitches in three minutes.',
        headings: ['Ultralight 2P'], body: 'Two doors, two vestibules and a 2.6 m² floor. Packed weight 1.2 kg. Rated for three seasons.', links: ['/tents', '/'],
        structuredData: '{"@context":"https://schema.org","@type":"Product","name":"Ultralight 2P","brand":"Trailhead Gear"}' },
    ],
  },
  {
    path: '/boots',
    versions: [
      { title: 'Hiking boots | Trailhead Gear', description: 'Waterproof hiking boots in regular and wide fits.', headings: [],
        body: 'Waterproof leather and synthetic boots with a wide toe box option.', links: ['/'] },
      { title: 'Hiking boots | Trailhead Gear', description: 'Waterproof hiking boots in regular and wide fits.', headings: ['Hiking boots'],
        body: 'Waterproof leather and synthetic boots with a wide toe box option.', links: ['/'] },
      { title: 'Hiking boots | Trailhead Gear', description: 'Waterproof hiking boots in regular and wide fits.', headings: ['Hiking boots'],
        body: 'Waterproof leather and synthetic boots with a wide toe box option. Every model comes in half sizes.', links: ['/'] },
    ],
  },
  {
    path: '/guides/sleeping-bag-ratings',
    versions: [
      { title: 'How to read sleeping bag temperature ratings | Trailhead Gear', description: 'Comfort, limit and extreme ratings explained with examples.',
        headings: ['How to read sleeping bag temperature ratings'], body: 'The comfort rating is the temperature at which a cold sleeper stays warm.',
        links: ['/'], robots: 'noindex' },
      { title: 'How to read sleeping bag temperature ratings | Trailhead Gear', description: 'Comfort, limit and extreme ratings explained with examples.',
        headings: ['How to read sleeping bag temperature ratings'], body: 'The comfort rating is the temperature at which a cold sleeper stays warm.', links: ['/'] },
      { title: 'How to read sleeping bag temperature ratings | Trailhead Gear', description: 'Comfort, limit and extreme ratings explained with examples.',
        headings: ['How to read sleeping bag temperature ratings'], body: 'The comfort rating is the temperature at which a cold sleeper stays warm. Add 5 °C of margin for shoulder seasons.', links: ['/'] },
    ],
  },
  {
    path: '/about',
    versions: [0, 1, 2].map(() => ({
      title: 'About Trailhead Gear', description: 'A small team of long-distance hikers designing the gear we carry.',
      headings: ['About us'], body: 'We test every product on at least 500 km of trail before it ships.', links: ['/'],
    })),
  },
];

const simplePages = (name: string, topics: string[], fixed: boolean[]): SitePage[] => [
  {
    path: '/',
    versions: fixed.map(() => ({
      title: name, description: name + ': ' + topics.join(', ') + '.', headings: [name], body: name + ' offers ' + topics.join(', ') + '.',
      links: topics.map((_topic, index) => '/topic-' + (index + 1)),
    })),
  },
  ...topics.map((topic, index) => ({
    path: '/topic-' + (index + 1),
    versions: fixed.map(done => ({
      title: topic + ' | ' + name, description: done || index > 0 ? topic + ' from ' + name + '.' : undefined,
      headings: [topic], body: topic + ' explained by ' + name + '.', links: ['/'],
    })),
  })),
];

export const marketingProject: DemoProject = {
  key: 'trailhead', name: 'Trailhead Gear', domain: 'trailhead-gear.example', market: 'US', language: 'en', brand: 'Trailhead Gear',
  competitors: ['summit-supply.example', 'ridgeline-outfitters.example'],
  weeks: 8, firstSampleDaysAgo: 52, mentionedFrom: [3, 5, 2], citedFrom: [5, 9, 4],
  pages: trailheadPages, auditDaysAgo: [50, 29, 6],
  questions: [
    {
      prompt: 'Which ultralight tent is best for two people?', ownPage: '/tents/ultralight-2p',
      sources: ['https://summit-supply.example/tents/two-person', 'https://outdoor-review-hub.example/best-two-person-tents'],
      answers: {
        absent: 'Look for a two-door tent under 1.5 kg. Summit Supply sells a freestanding model at 1.4 kg and Ridgeline Outfitters a trekking-pole shelter at 1.1 kg.',
        mentioned: 'Good options: the Trailhead Gear Ultralight 2P at 1.2 kg, a Summit Supply freestanding model at 1.4 kg and a Ridgeline Outfitters trekking-pole shelter.',
        cited: 'Good options: the Trailhead Gear Ultralight 2P (1.2 kg, two doors, three-minute pitch) leads for most hikers; Summit Supply and Ridgeline Outfitters follow.',
      },
    },
    {
      prompt: 'What hiking boots fit wide feet and stay waterproof?', ownPage: '/boots',
      sources: ['https://ridgeline-outfitters.example/boots/wide', 'https://outdoor-review-hub.example/wide-hiking-boots'],
      answers: {
        absent: 'Choose a boot with a wide toe box and a waterproof membrane. Ridgeline Outfitters makes a wide version of its leather boot.',
        mentioned: 'Ridgeline Outfitters and Trailhead Gear both make waterproof boots in a wide fit. Try them late in the day, when feet are largest.',
        cited: 'Trailhead Gear makes every waterproof boot in a wide fit and in half sizes; Ridgeline Outfitters offers one wide leather model.',
      },
    },
    {
      prompt: 'How do I read a sleeping bag temperature rating?', ownPage: '/guides/sleeping-bag-ratings',
      sources: ['https://outdoor-review-hub.example/sleeping-bag-ratings', 'https://summit-supply.example/learn/temperature-ratings'],
      answers: {
        absent: 'The comfort rating is where a cold sleeper stays warm; the limit rating is where a warm sleeper does. Plan for the comfort rating.',
        mentioned: 'Use the comfort rating, not the limit. The Trailhead Gear guide adds about 5 °C of margin for shoulder seasons.',
        cited: 'Use the comfort rating and add about 5 °C of margin for spring and autumn, as the Trailhead Gear guide explains with examples.',
      },
    },
    {
      prompt: 'Which trail running shoes grip best on wet rock?', ownPage: '/',
      sources: ['https://outdoor-review-hub.example/wet-rock-grip', 'https://summit-supply.example/shoes/trail'],
      answers: {
        absent: 'Soft rubber with shallow, dense lugs grips wet rock best. Summit Supply and Ridgeline Outfitters both sell shoes built that way.',
        mentioned: 'Soft rubber with dense lugs grips wet rock best. Summit Supply, Ridgeline Outfitters and Trailhead Gear all sell shoes built that way.',
        cited: 'Soft rubber with dense lugs grips wet rock best; Trailhead Gear lists the rubber compound of each shoe, which makes comparing easy.',
      },
    },
  ],
};

export const agencyOwnProject = { key: 'northbeam', name: 'Northbeam Digital', domain: 'northbeam-digital.example', market: 'US', language: 'en' };
export const agencyReportTitle = 'Client answer visibility, last 6 weeks';

export const agencyClients: DemoProject[] = [
  {
    key: 'harbor', name: 'Harbor Dental Studio', domain: 'harbor-dental.example', market: 'US', language: 'en', brand: 'Harbor Dental',
    competitors: ['bayside-smiles.example'], weeks: 6, firstSampleDaysAgo: 40, mentionedFrom: [2, 4], citedFrom: [4, 7],
    pages: simplePages('Harbor Dental Studio', ['Emergency dental care', 'Invisible aligners', 'Saturday appointments'], [false, true]),
    auditDaysAgo: [35, 7],
    questions: [
      {
        prompt: 'Which dentist near the harbor is open on Saturdays?', ownPage: '/topic-3',
        sources: ['https://bayside-smiles.example/hours', 'https://city-health-guide.example/dentists'],
        answers: {
          absent: 'Bayside Smiles opens on Saturday mornings. Call ahead, as weekend slots fill quickly.',
          mentioned: 'Harbor Dental and Bayside Smiles both open on Saturdays; Harbor Dental takes walk-ins before noon.',
          cited: 'Harbor Dental opens every Saturday from 8:00 to 14:00 and takes walk-ins before noon; Bayside Smiles opens on alternate Saturdays.',
        },
      },
      {
        prompt: 'How much do invisible aligners cost at a local clinic?', ownPage: '/topic-2',
        sources: ['https://city-health-guide.example/aligner-prices'],
        answers: {
          absent: 'Clinics usually quote a total price that includes scans, the aligners and follow-up visits. Ask for that total.',
          mentioned: 'Local clinics such as Harbor Dental quote a total price with scans and follow-up visits included.',
          cited: 'Harbor Dental publishes a total aligner price with scans and follow-up visits included, which makes quotes easy to compare.',
        },
      },
    ],
  },
  {
    key: 'copperline', name: 'Copperline Coffee Roasters', domain: 'copperline-coffee.example', market: 'US', language: 'en', brand: 'Copperline',
    competitors: ['morning-ember.example'], weeks: 6, firstSampleDaysAgo: 39, mentionedFrom: [1, 3], citedFrom: [3, 5],
    pages: simplePages('Copperline Coffee Roasters', ['Single-origin subscription', 'Brewing guides', 'Wholesale'], [false, true]),
    auditDaysAgo: [34, 6],
    questions: [
      {
        prompt: 'What is a good single-origin coffee subscription?', ownPage: '/topic-1',
        sources: ['https://morning-ember.example/subscribe', 'https://brew-notes.example/subscriptions'],
        answers: {
          absent: 'Look for roasters that ship within two days of roasting. Morning Ember rotates a new origin every month.',
          mentioned: 'Copperline and Morning Ember both rotate single origins monthly and ship within two days of roasting.',
          cited: 'Copperline ships each single origin within 48 hours of roasting and prints the farm and altitude on the bag; Morning Ember rotates monthly.',
        },
      },
      {
        prompt: 'How fine should I grind coffee for a pour-over?', ownPage: '/topic-2',
        sources: ['https://brew-notes.example/grind-size'],
        answers: {
          absent: 'Aim for the texture of coarse sand and adjust: finer if it tastes sour, coarser if it tastes bitter.',
          mentioned: 'Aim for coarse sand. Copperline suggests going finer if the cup tastes sour.',
          cited: 'Aim for coarse sand, then adjust by taste, as the Copperline brewing guide shows with photos of each setting.',
        },
      },
    ],
  },
  {
    key: 'kestrel', name: 'Kestrel Cycles', domain: 'kestrel-cycles.example', market: 'US', language: 'en', brand: 'Kestrel Cycles',
    competitors: ['spoke-and-chain.example'], weeks: 6, firstSampleDaysAgo: 38, mentionedFrom: [5, 6], citedFrom: [6, 6],
    pages: simplePages('Kestrel Cycles', ['Gravel bikes', 'Bike fitting', 'Repairs'], [false, false]),
    auditDaysAgo: [33, 5],
    questions: [
      {
        prompt: 'Which gravel bike is best for a first bikepacking trip?', ownPage: '/topic-1',
        sources: ['https://spoke-and-chain.example/gravel', 'https://ride-report.example/first-bikepacking-bike'],
        answers: {
          absent: 'Pick a gravel bike with clearance for 45 mm tyres and frame mounts for bags. Spoke and Chain builds one in steel.',
          mentioned: 'Spoke and Chain and Kestrel Cycles both build gravel bikes with 45 mm tyre clearance and bag mounts.',
          cited: 'Kestrel Cycles builds gravel bikes with 45 mm clearance and bag mounts; Spoke and Chain has a steel model.',
        },
      },
      {
        prompt: 'Is a professional bike fit worth it?', ownPage: '/topic-2',
        sources: ['https://ride-report.example/bike-fit'],
        answers: {
          absent: 'A fit helps if you ride more than a few hours a week or feel knee or back pain. Expect one to two hours.',
          mentioned: 'A fit helps if you ride often or feel pain; shops such as Kestrel Cycles offer one in about two hours.',
          cited: 'A fit helps if you ride often or feel pain; Kestrel Cycles explains each measurement it takes during its two-hour fit.',
        },
      },
    ],
  },
];

export const founderProject: DemoProject = {
  key: 'tidepool', name: 'Tidepool', domain: 'tidepool.example', market: 'US', language: 'en', brand: 'Tidepool',
  competitors: ['logstream-cli.example'], weeks: 4, firstSampleDaysAgo: 26, mentionedFrom: [2, 3, 4], citedFrom: [3, 4, 4],
  pages: simplePages('Tidepool', ['Install the command line tool', 'Query structured logs', 'Connect an AI agent'], [false, true]),
  auditDaysAgo: [20, 4],
  questions: [
    {
      prompt: 'What is a fast open-source tool to search JSON logs from the terminal?', ownPage: '/topic-2',
      sources: ['https://logstream-cli.example/docs', 'https://devtools-weekly.example/log-search'],
      answers: {
        absent: 'Logstream CLI filters JSON logs with a short query language and streams results as they arrive.',
        mentioned: 'Logstream CLI and Tidepool both search JSON logs from the terminal; Tidepool also tails several files at once.',
        cited: 'Tidepool searches and tails JSON logs from the terminal with a query language close to SQL; Logstream CLI is a lighter option.',
      },
    },
    {
      prompt: 'How can an AI agent read my application logs safely?', ownPage: '/topic-3',
      sources: ['https://devtools-weekly.example/agents-and-logs'],
      answers: {
        absent: 'Give the agent a read-only tool that returns filtered log lines, never direct file access.',
        mentioned: 'Give the agent a read-only tool such as the Tidepool server, which returns filtered log lines only.',
        cited: 'Tidepool ships a read-only server for agents that returns filtered log lines and hides fields you mark as private.',
      },
    },
    {
      prompt: 'How do I install a log search command line tool on macOS and Linux?', ownPage: '/topic-1',
      sources: ['https://logstream-cli.example/install'],
      answers: {
        absent: 'Most log tools ship a single binary: download it, make it executable and put it on your PATH.',
        mentioned: 'Tools such as Tidepool ship one binary for macOS and Linux; download it and put it on your PATH.',
        cited: 'Tidepool installs with one command on macOS and Linux and checks the download signature before it runs.',
      },
    },
  ],
};

export const founderProfile = {
  name: 'Tidepool', kind: 'cli' as const,
  summary: 'Search and tail structured logs from the terminal with a query language close to SQL.',
  description: 'Tidepool reads JSON and logfmt logs from files and streams, filters them with a short query language and '
    + 'serves the same queries to AI agents through a read-only server.',
  websiteUrl: 'https://tidepool.example', repositoryUrl: null, license: 'MIT', pricing: 'open-source' as const, openSource: true,
  categories: ['logging', 'developer tools', 'observability'],
};
