// SPDX-License-Identifier: Apache-2.0
// The mentions part of the example workspace: buyer questions, cited pages, prospects, and one thread per state.
// The pages of every site are in tests/standin/reference-app/outreach.exchanges.json.
const site = 'https://slotwise.example.com';

// The thread of this site was started nine days ago, so its follow-up is due. history.mjs moves it back.
export const quietSite = 'quiet.example.org';

const sites = {
  draft: 'https://reviews.example.org/salon-guides/best-booking-apps',
  written: 'https://salonweekly.example.org/booking-software',
  approved: 'https://chairside.example.org/tools',
  waiting: 'https://beautydesk.example.org/apps',
  quiet: 'https://' + quietSite + '/lists/booking',
  replied: 'https://hairpress.example.org/guides/no-shows',
  needsYou: 'https://sponsored.example.org/best-apps',
  live: 'https://localshops.example.org/software',
  removed: 'https://stylists.example.org/resources',
  declined: 'https://nothanks.example.org/blog/tools',
  redirected: 'https://handover.example.org/booking',
  noAnswer: 'https://silent.example.org/apps',
  skippedPitch: 'https://offseason.example.org/tools',
  skipped: 'https://gardening.example.org/tools',
  offline: 'https://offline.example.org/salon-apps',
};

const message = 'Hello,\n\nYou wrote "We tested each app with a small salon team" and Slotwise was built for that team: '
  + site + '/\n\nWould you add it to the list?';

async function questions(api, base) {
  const { revision } = await api.get(base + '/buyer-questions');
  await api.put(base + '/buyer-questions', { revision, competitors: ['rival.example', 'bookfast.example'],
    questions: ['Which salon booking app is best for a small team?', 'How do I cut salon no-shows?',
      'What does salon booking software cost?', 'Which salon app sends reminders?'] });
  await api.patch('providers/brave-answers/settings', { credentials: { apiKey: 'made-up-key' } });
  const { pages } = await api.get(base + '/cited-pages');
  for (const { pageId } of pages.slice(0, 3)) await api.post(base + '/cited-pages/' + pageId + '/check');
}

async function targeting(api, base) {
  const { revision } = await api.get(base + '/outreach/targeting');
  await api.put(base + '/outreach/targeting', { revision, skipReasons: [], languages: ['en'] });
  await api.post(base + '/outreach/blocked-domains', { domains: ['linkfarm.example.org'] });
  await api.put(base + '/outreach/sender', { name: 'Marie Laurent', company: 'Slotwise',
    postalAddress: '1 Example Street, Springfield',
    optOut: 'If you would rather not hear from me about this, reply and I will not write again.' });
  await api.put(base + '/outreach/follow-up-settings', { days: 7, limit: 2 });
}

async function prospects(api, base) {
  await api.post(base + '/prospects/refresh');
  await api.post(base + '/prospects/import', { addresses: Object.values(sites), note: 'From the list of the spring fair' });
  const { prospects: listed } = await api.get(base + '/prospects?limit=100');
  const byAddress = new Map(listed.map((prospect) => [prospect.address, prospect]));
  const found = {};
  for (const [name, address] of Object.entries(sites)) {
    const { id } = byAddress.get(address);
    await api.post(base + '/prospects/' + id + '/check');
    const decision = name === 'skipped' ? { state: 'skipped', skipReason: 'Not about salons' } : { state: 'shortlisted' };
    if (name !== 'offline') await api.patch(base + '/prospects/' + id, decision);
    found[name] = id;
  }
  return found;
}

export async function fillMentions(api, project) {
  const base = 'projects/' + project;
  await questions(api, base);
  await targeting(api, base);
  const ids = await prospects(api, base);

  const prepare = (name) => api.post(base + '/pitches', { prospectId: ids[name] });
  const at = ({ id }) => base + '/pitches/' + id;
  async function approved(name) {
    const draft = await prepare(name);
    const host = new URL(sites[name]).host;
    const written = await api.patch(at(draft), { revision: draft.revision, subject: 'One more app for your list',
      body: message, recipient: 'editor@' + host, recipientName: 'Dana' });
    return api.post(at(draft) + '/approve', { contentHash: written.contentHash });
  }
  async function sent(name) {
    const pitch = await approved(name);
    await api.post(at(pitch) + '/sent', { contentHash: pitch.contentHash, via: 'mail-app', note: 'From my work address' });
    const { threads } = await api.get(base + '/outreach?prospectId=' + ids[name]);
    return base + '/outreach/' + threads[0].id;
  }
  async function change(thread, input) {
    const { revision } = await api.get(thread);
    return api.patch(thread, { revision, ...input });
  }
  const reply = (thread, text, origin) => api.post(thread + '/replies', { text, origin });

  const draft = await prepare('draft');
  await api.post(base + '/prospects/' + ids.draft + '/contacts/refresh');
  await api.patch(at(draft), { revision: draft.revision, subject: 'A tenth app for your list', recipient: 'editor@reviews.example.org',
    body: 'Hi Dana,\n\nYou wrote "we tested every app with a big team" and Slotwise was built for small salons: ' + site + '/' });
  const written = await prepare('written');
  await api.post(at(written) + '/write', { writerId: 'claude' });
  await approved('approved');
  const skipped = await prepare('skippedPitch');
  await api.post(at(skipped) + '/skip', { reason: 'Their list is only updated in spring' });

  await sent('waiting');
  await sent('quiet');
  await reply(await sent('replied'), 'Thanks, I will try it with our team this week. Does it work on a tablet?');
  await reply(await sent('needsYou'), 'Happy to list it for a $50 fee.', 'agent');
  const live = await sent('live');
  await reply(live, 'Good idea, it is on the page now.');
  await change(live, { state: 'agreed', placementUrl: 'https://localshops.example.org/software-with-slotwise' });
  await api.post(live + '/check');
  const removed = await sent('removed');
  await change(removed, { state: 'live', placementUrl: sites.removed });
  await api.post(removed + '/check');
  const declined = await sent('declined');
  await reply(declined, 'We do not add tools to this page any more.');
  await change(declined, { state: 'declined', note: 'Polite no. Ask again next year.' });
  const redirected = await sent('redirected');
  await reply(redirected, 'I left the desk. Please write to Sam, sam@handover.example.org.');
  await api.post(redirected + '/redirect', { recipient: 'sam@handover.example.org', recipientName: 'Sam' });
  await change(await sent('noAnswer'), { state: 'no-answer' });
}
