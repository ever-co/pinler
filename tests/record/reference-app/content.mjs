// SPDX-License-Identifier: Apache-2.0
// The content part of the example workspace: the plan, articles in every state, page sets, and the places they go to.
const site = 'https://slotwise.example.com';
const competitor = 'Bookfast';

const paragraphs = [
  'An empty chair still costs rent, light and wages, so a missed visit is the most expensive hour of the day.',
  'Most people who miss a visit did not plan to. They booked weeks ago, the day filled up, and moving it felt like work.',
  'Start with one change and keep it for a month. Write down every missed visit, the day, the service and the reason.',
  'The front desk knows the regulars who forget. Call those few by name and leave the rest to the reminder.',
  'A short message works better than a long one. Give the day, the time, the name of the stylist and one link to move it.',
  'Keep a list of people who would take an earlier slot. When a chair comes free, write to the first three on it.',
  'A small deposit changes who books, not how many. People who mean to come do not mind paying part of it early.',
  'Say the rule where people book, in one sentence, and say it again in the message that confirms the visit.',
  'Check the numbers on the same day every week. Two weeks tell you little, and six weeks tell you what to keep.',
  'When something works, write it down for the next person at the desk, so the habit stays when people change.',
];

function article(opening, headings) {
  const sections = headings.map((heading, index) => {
    const first = paragraphs[(index * 3) % paragraphs.length];
    const second = paragraphs[(index * 3 + 1) % paragraphs.length];
    const third = paragraphs[(index * 3 + 2) % paragraphs.length];
    return '## ' + heading + '\n\n' + first + ' ' + second + '\n\n' + third;
  });
  return [opening, ...sections].join('\n\n');
}

const calculator = '<label>Empty chairs a week <input id="chairs" type="number" value="4"></label>\n'
  + '<button type="button" id="go">Work it out</button>\n<p id="cost"></p>\n<script>\n'
  + 'go.onclick = () => { cost.textContent = "About " + Number(chairs.value) * 35 * 52 + " a year"; };\n</script>';

const articles = {
  noShows: {
    headline: 'How to cut no-shows at a salon', keyword: 'salon no-shows', brief: 'Four habits, in the order a small salon can start them.',
    metaDescription: 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.',
    markdown: article('Salon no-shows cost a chair a full slot. The [booking features](' + site + '/features) help with two of the four habits below.',
      ['Remind the day before', 'Ask for a deposit', 'Make moving a visit easy', 'Keep a waiting list']),
  },
  cost: {
    headline: 'What salon no-shows cost', keyword: 'cost of no-shows',
    metaDescription: 'What a missed salon appointment costs in a year, and how to work it out for your own chairs in a minute.',
    markdown: article('The cost of no-shows is easy to work out: count the empty chairs of a week.', ['Count the chairs', 'Work out the year', 'Choose one change']),
  },
  deposits: {
    headline: 'How much deposit should a salon ask for?', keyword: 'salon deposit',
    metaDescription: 'A salon deposit that people accept: how much to ask, when to give it back, and how to say the rule in a sentence.',
    markdown: article('A salon deposit works when it is small, clear and easy to get back.', ['How much to ask', 'When to give it back', 'How to say it']),
  },
  reminders: {
    headline: 'Text or e-mail: which reminder do clients read?', keyword: 'appointment reminder',
    metaDescription: 'An appointment reminder only helps when it is read. When to send a text, when an e-mail is enough, and what to write.',
    markdown: article('An appointment reminder has one job: the client should know the day and the time.', ['When a text is better', 'When an e-mail is enough', 'What to write']),
  },
  // Names a company the project never wants named, has a figure without a source and no description.
  giftCards: { headline: 'Gift cards for salons', metaDescription: '',
    markdown: 'Unlike ' + competitor + ', gift cards sell themselves. Salons sell 30% more in December.' },
  waitingList: { headline: 'A waiting list that fills empty chairs', keyword: 'salon waiting list' },
  refused: { headline: 'Opening hours clients can plan around', keyword: 'salon opening hours' },
};

const planned = [
  { headline: 'How to price a colour correction', keyword: 'colour correction price' },
  { headline: 'Booking rules your clients will accept', brief: 'Short. One rule per section, each with the sentence to copy.' },
];

async function places(api, base) {
  await api.patch(base + '/site', { articleAddress: site + '/blog/{slug}', indexNow: true });
  const webhook = await api.post(base + '/webhooks', { url: site + '/hooks/pinler' });
  await api.post(base + '/webhooks', { url: 'https://old-site.example.com/hooks/pinler' });
  const journal = await api.post(base + '/cms-connections', { kind: 'wordpress', siteUrl: 'https://journal.example.com/blog/', user: 'editor',
    password: 'made up pass word' });
  await api.post(base + '/cms-connections/' + journal.id + '/check');
  await api.post(base + '/cms-connections', { kind: 'ghost', siteUrl: 'https://news.example.com/',
    key: '0123456789abcdef01234567:' + 'ab'.repeat(32), publishAs: 'draft' });
  await api.put('github-connection', { token: 'ghp_' + 'madeup'.repeat(6) });
  await api.patch(base + '/repository', { repository: 'slotwise-example/website', folder: 'content/blog', enabled: true });
  await api.post(base + '/repository/check');
  return webhook.id;
}

async function linkPages(api, base) {
  await api.post(base + '/link-pages', { url: site + '/demo', title: 'Book a demo' });
  await api.post(base + '/link-pages/refresh');
  const pages = await api.get(base + '/link-pages');
  const pricing = pages.find(({ url }) => url.endsWith('/pricing'));
  await api.patch(base + '/link-pages/' + pricing.id, { excluded: true });
}

async function plan(api, base) {
  const wanted = [...Object.values(articles).map(({ headline, keyword, brief }) => ({ headline, keyword, brief })), ...planned];
  const { inserted } = await api.post(base + '/headlines', { headlines: wanted });
  await api.post(base + '/suggestions', { limit: 10 });
  const [first] = await api.get(base + '/headlines?state=suggested');
  await api.post(base + '/headlines/' + first.id + '/decline');
  const { id: pricing } = inserted.find(({ headline }) => headline === planned[0].headline);
  await api.patch(base + '/headlines/' + pricing, { prioritized: true });
  return new Map(inserted.map(({ headline, id }) => [headline, id]));
}

async function writeWithModel(api, base, headline) {
  await api.post(base + '/headlines/' + headline + '/write', { writerId: 'claude' });
  await api.until(base + '/headlines/' + headline + '/writing', ({ state }) => ['done', 'failed'].includes(state));
}

// Waits until every place that answers has its news, so each fill ends in the same states.
async function delivered(api, base, webhook) {
  const finished = (entries) => entries.every(({ state }) => !['queued', 'sending'].includes(state));
  await api.until(base + '/webhooks/' + webhook + '/deliveries', finished);
  await api.until(base + '/repository-syncs', finished);
  await api.until(base + '/index-pings', finished);
  for (const { id } of await api.get(base + '/cms-connections')) await api.until(base + '/cms-connections/' + id + '/syncs', finished);
}

async function pageSet(api, base) {
  const set = await api.post(base + '/page-sets', { name: 'Barbers by city',
    fields: [{ name: 'city', label: 'City', type: 'text', required: true }, { name: 'shops', label: 'Shops', type: 'number' },
      { name: 'streets', label: 'Streets', type: 'list' }],
    headlineTemplate: 'Online booking for barbers in {{city}}',
    metaTemplate: 'Book a barber in {{city}} online{{#if shops}}, with {{shops}} shops taking bookings{{/if}}, and stop losing chairs to no-shows.',
    bodyTemplate: article('Barbers in {{city}} lose chairs to no-shows.\n\n{{#each streets}}- {{this}}\n{{/each}}',
      ['Book online', 'Remind the day before', 'Ask for a deposit']) });
  await api.post(base + '/page-sets/' + set.id + '/rows', { rows: [
    { city: 'Leeds', shops: 12, streets: ['Briggate', 'Call Lane'] }, { city: 'York', shops: 5, streets: ['Stonegate'] }, { city: 'Bristol' }] });
  const rows = await api.get(base + '/page-sets/' + set.id + '/rows');
  await api.post(base + '/page-sets/' + set.id + '/pages', { rows: [rows[0].id] });
}

export async function fillContent(api, project, answerOutside) {
  const base = 'projects/' + project + '/content';
  await api.put(base + '/settings', { audience: 'Owners of salons with one to five chairs', cover: ['no-shows', 'deposits', 'reminders'],
    avoid: ['medical advice'], excludedCompetitors: [competitor], language: 'en', paceCount: 2, pacePeriod: 'week',
    nofollowExternalLinks: true, followedDomains: ['blog.example.org'], linkRefreshDays: 7 });
  const webhook = await places(api, base);
  const { keyLocation, indexNowKey } = await api.get(base + '/site');
  await answerOutside([{ name: 'the key file of the search engines', request: { url: keyLocation },
    answer: { headers: { 'content-type': 'text/plain' }, text: indexNowKey } }]);
  await api.post(base + '/site/key-check');
  await linkPages(api, base);
  const headlines = await plan(api, base);

  const submit = ({ headline, metaDescription, markdown, sources }) =>
    api.post(base + '/headlines/' + headlines.get(headline) + '/article', { metaDescription, markdown, sources });
  const approve = ({ id, contentHash }) => api.post(base + '/articles/' + id + '/approve', { contentHash });
  const publish = async (draft) => {
    const approved = await approve(draft);
    return api.post(base + '/articles/' + draft.id + '/publish', { contentHash: approved.contentHash });
  };

  const noShows = await submit(articles.noShows);
  const covered = await api.put(base + '/articles/' + noShows.id + '/cover', { revision: noShows.revision,
    page: 'https://commons.wikimedia.org/wiki/File:Salon_chair.jpg', alt: 'An empty salon chair by a window' });
  await publish(covered);
  const cost = await submit(articles.cost);
  await approve(await api.put(base + '/articles/' + cost.id + '/tool', { revision: cost.revision, title: 'No-show cost calculator',
    html: calculator, height: 220 }));
  const deposits = await submit(articles.deposits);
  await publish(deposits);
  await delivered(api, base, webhook);
  await api.post(base + '/articles/' + deposits.id + '/unpublish');
  await delivered(api, base, webhook);
  const reminders = await submit(articles.reminders);
  const second = await api.patch(base + '/articles/' + reminders.id, { revision: reminders.revision,
    markdown: articles.reminders.markdown + '\n\n## Ask which one they want\n\n' + paragraphs[4] });
  await api.patch(base + '/articles/' + reminders.id, { revision: second.revision, title: 'Text or e-mail: which reminder gets read?' });
  await submit(articles.giftCards);

  await api.patch('providers/claude/settings', { credentials: { apiKey: 'made-up-key' } });
  await writeWithModel(api, base, headlines.get(articles.waitingList.headline));
  await writeWithModel(api, base, headlines.get(articles.refused.headline));
  await pageSet(api, base);
}
