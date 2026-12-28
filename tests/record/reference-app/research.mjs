// SPDX-License-Identifier: Apache-2.0
// The research part of the example workspace: a booking app for salons, with eight weeks of history.
const competitors = 'rival.example\nbookfast.example';
const questions = [
  { prompt: 'Which salon booking app is best for a small team?', page: 'https://slotwise.example.com/features' },
  { prompt: 'How do I cut salon no-shows?', page: 'https://slotwise.example.com/guides/no-shows' },
  { prompt: 'What does salon booking software cost?', page: 'https://slotwise.example.com/pricing' },
];
const engines = [{ name: 'Chat assistant', model: 'general-2026-10' }, { name: 'Search overview' }];
const sampleDays = [56, 42, 28, 14, 3];

// The product is absent at first, then named, then cited, so every state of the comparison has samples.
function answerFor(question, week, engine) {
  const stage = week + (engine === 0 ? 1 : 0);
  if (stage < 2) {
    return { answer: 'Rival and Bookfast are the usual picks for a small team.',
      citations: ['https://rival.example/pricing', 'https://blog.example.org/best-booking'] };
  }
  if (stage < 4) {
    return { answer: 'Rival, Bookfast and Slotwise all take bookings online and send reminders.',
      citations: ['https://blog.example.org/best-booking', 'https://bookfast.example/reminders'] };
  }
  return { answer: 'Slotwise asks for a deposit at booking, which its guide explains with numbers. Rival does not.',
    citations: [question.page, 'https://rival.example/pricing'] };
}

async function answers(api, project) {
  for (const [week, daysAgo] of sampleDays.entries()) {
    for (const [engine, { name, model }] of engines.entries()) {
      for (const [index, question] of questions.entries()) {
        const { answer, citations } = answerFor(question, week, engine);
        const input = { prompt: question.prompt, engine: name, answer, citations, brand: 'Slotwise',
          comparisonDomains: competitors, ...(model ? { model } : {}) };
        await api.run(project, 'answer-' + engine + '-' + index, { daysAgo, providerId: 'answer-evidence',
          capability: 'answers', input });
      }
    }
  }
  // A source that named no citations at all, which the comparison counts apart.
  await api.run(project, 'answer-without-sources', { daysAgo: 3, providerId: 'answer-evidence', capability: 'answers',
    input: { prompt: questions[0].prompt, engine: 'Voice assistant', answer: 'Try Slotwise.', brand: 'Slotwise' } });
}

const page = (title, description, body) => '<!doctype html><html lang="en"><head><title>' + title + '</title>'
  + (description ? '<meta name="description" content="' + description + '">' : '') + '</head><body><h1>' + title
  + '</h1><p>' + body + '</p></body></html>';

async function audits(api, project) {
  const url = 'https://slotwise.example.com/';
  const live = { providerId: 'page-audit', capability: 'audit', input: { url, maxPages: 10, discovery: 'sitemaps' } };
  const completed = [];
  for (const daysAgo of [30, 9, 1]) completed.push(await api.run(project, 'audit', { ...live, daysAgo }));
  await api.run(project, 'audit-snapshot', { daysAgo: 6, providerId: 'page-audit', capability: 'audit',
    input: { url, html: page('Salon booking', '', 'Online booking for salons.') } });
  return completed;
}

async function ranks(api, project) {
  const captures = ['numeric rank', 'recorded absence', 'site listed', 'empty results', 'partial results'];
  for (const keyword of captures) {
    await api.run(project, 'rank-' + keyword.replaceAll(' ', '-'), { daysAgo: 12, providerId: 'rank-archive-fixture',
      capability: 'rank', input: { keyword } });
  }
  await api.run(project, 'keywords', { daysAgo: 11, providerId: 'rank-archive-fixture', capability: 'keywords', input: {} });
  await api.run(project, 'news', { daysAgo: 2, providerId: 'news-sample', capability: 'news',
    input: { query: 'salon no-shows' } });
  await api.run(project, 'measure', { daysAgo: 4, providerId: 'metered-sample', capability: 'measure',
    input: { samples: 3, term: 'salon booking' } });
}

async function plans(api, project, auditRuns) {
  const base = 'projects/' + project;
  for (const run of auditRuns.filter(({ status }) => status === 'completed')) await api.post(base + '/briefs', { runId: run.id });
  const actions = await api.get(base + '/actions');
  const changes = [{ status: 'in_progress', priority: 'high', owner: 'Marie Laurent' },
    { status: 'implemented', owner: 'Dana Ortiz' }, { status: 'dismissed', priority: 'low' }];
  for (const [index, change] of changes.entries()) {
    if (actions[index]) await api.patch(base + '/actions/' + actions[index].id, change);
  }
  const watches = [
    { name: 'Salon booking app', kind: 'keyword', providerId: 'rank-archive-fixture', capability: 'rank',
      input: { keyword: 'numeric rank' } },
    { name: 'Home page', kind: 'page', providerId: 'page-audit', capability: 'audit',
      input: { url: 'https://slotwise.example.com/', maxPages: 1 } },
    { name: 'News about no-shows', kind: 'custom', providerId: 'news-sample', capability: 'news',
      input: { query: 'salon no-shows' } },
  ];
  const saved = [];
  for (const watch of watches) saved.push(await api.post(base + '/watchlist', watch));
  await api.post(base + '/watchlist/' + saved[0].id + '/schedules', { intervalMinutes: 10080 });
  const paused = await api.post(base + '/watchlist/' + saved[1].id + '/schedules', { intervalMinutes: 43200 });
  await api.patch(base + '/schedules/' + paused.id, { enabled: false });
}

const day = (daysAgo) => new Date(Date.now() - daysAgo * 86_400_000).toISOString().slice(0, 10);

async function viewsAndAlerts(api, project) {
  const base = 'projects/' + project;
  await api.post(base + '/saved-views', { name: 'Last month against this month', report: 'answer-cohorts',
    filters: { baselineFrom: day(60), baselineTo: day(21), currentFrom: day(20), currentTo: day(0) } });
  await api.post(base + '/saved-views', { name: 'Audits of the last 30 days', report: 'audit-history',
    filters: { from: day(31), to: day(0) } });
  const old = await api.post(base + '/saved-views', { name: 'Spring launch', report: 'audit-history', filters: {} });
  await api.patch(base + '/saved-views/' + old.id, { revision: old.revision, archived: true });
  const triggers = ['run-failed', 'rank-changed', 'listing-removed', 'submissions-weekly', 'outreach-needs-you', 'pitch-drafted',
    'mention-live', 'mention-removed'];
  for (const trigger of triggers) {
    await api.post(base + '/alert-rules', { trigger, sinkId: 'inbox' });
  }
  await api.post(base + '/alert-rules', { trigger: 'run-failed', sinkId: 'local-file' });
  // An unknown capture makes the supplier fail, which raises the alert of the rule above.
  await api.run(project, 'failed-rank', { providerId: 'rank-archive-fixture', capability: 'rank',
    input: { keyword: 'nobody recorded this' } });
}

export async function fillResearch(api) {
  const { id } = await api.post('projects', { name: 'Slotwise', domain: 'slotwise.example.com' });
  await answers(api, id);
  const auditRuns = await audits(api, id);
  await ranks(api, id);
  await plans(api, id, auditRuns);
  await viewsAndAlerts(api, id);
  return { id, auditRuns };
}
