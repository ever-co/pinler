// SPDX-License-Identifier: Apache-2.0
// The submissions part of the example workspace: one made-up list or directory for each state an entry can reach.
// The lists are in tests/standin/reference-app/destinations, what they answer in submissions.exchanges.json.
const pull = (list, number) => 'https://github.com/example-org/' + list + '/pull/' + number;

// Lists whose pull request a person opened by hand, with the answer its readers gave.
const answeredLists = [
  { list: 'awesome-booking', number: 7 }, { list: 'awesome-small-business', number: 12 }, { list: 'awesome-local-shops', number: 3 }];

export async function fillSubmissions(api, project) {
  const base = 'projects/' + project;
  const at = ({ id }) => base + '/submissions/' + id;
  await api.post(base + '/profile/facts');
  await api.put(base + '/submission-campaign', { goal: 'fit', size: 12, paceCount: 2, pacePer: 'week' });
  const { targets } = await api.get(base + '/submission-campaign');
  const proposed = targets.filter(({ state }) => state === 'proposed').map((target) => target.destination.id);
  const own = (id) => id.includes('example');
  const others = proposed.filter((id) => !own(id));
  await api.post(base + '/submission-campaign/targets', { destinationId: others[0], decision: 'approve' });
  await api.post(base + '/submission-campaign/targets', { destinationId: others[1], decision: 'drop' });

  const prepare = (destinationId, section) => api.post(base + '/submissions', { destinationId, section });
  async function approved(destinationId, section) {
    const draft = await prepare(destinationId, section);
    return api.post(at(draft) + '/approve', { contentHash: draft.contentHash });
  }
  const recorded = (entry, url) => api.post(at(entry) + '/result', { url, route: 'manual' });

  for (const { list, number } of answeredLists) {
    const entry = await approved('github:example-org/' + list, 'Business');
    await recorded(entry, pull(list, number));
    await api.post(at(entry) + '/check');
  }
  for (const list of ['awesome-salon-software', 'awesome-closed-forks']) {
    const entry = await approved('github:example-org/' + list, 'Business');
    await api.post(at(entry) + '/send');
    await api.until(at(entry), ({ state }) => state !== 'sending');
  }
  await prepare('github:example-org/awesome-scheduling');
  await approved('github:example-org/awesome-self-employed', 'Business');
  const skipped = await prepare('directory:example-fair');
  await api.post(at(skipped) + '/skip');
  const withdrawn = await approved('directory:example-market');
  await api.post(at(withdrawn) + '/withdraw');

  const listed = await approved('directory:example-salon-directory');
  await recorded(listed, 'https://salon-directory.example.org/listing/slotwise');
  await api.post(at(listed) + '/check');
  const removed = await approved('directory:example-shop-apps');
  await recorded(removed, 'https://shop-apps.example.org/apps/slotwise');
  await api.post(at(removed) + '/check');
  await api.post(at(removed) + '/check');
  const waiting = await approved('directory:example-local-tools');
  await recorded(waiting, 'https://local-tools.example.org/submit/thanks');
  await api.post(at(waiting) + '/check');

  const report = await api.post(base + '/submissions/report/share', { hours: 720 });
  const badge = await api.post(base + '/submissions/badge');
  return { report, badge };
}
