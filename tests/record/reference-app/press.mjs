// SPDX-License-Identifier: Apache-2.0
// The press releases of the example workspace: one to fix, one approved and one archived.
const paragraph = 'Salons that take bookings by phone lose the calls that come while both hands are busy. Slotwise takes them day and '
  + 'night, asks for a deposit at booking and reminds every client the day before. Clients move a visit with one link, and the '
  + 'freed hour goes to the next person on the waiting list.';
const body = ['Slotwise 2.0 is out today with a waiting list that fills free chairs.', paragraph,
  'The waiting list keeps a name, a phone number and the hours that suit. When a chair comes free, three people get a message '
  + 'at once and the first answer gets the visit. The front desk sees who was asked and who said yes.', paragraph,
  'Deposits stay the choice of each salon. The rule is shown where people book and again in the message that confirms the visit, '
  + 'so nobody is surprised by it later. A salon can switch deposits off for regulars.'].join('\n\n');

export async function fillPress(api, project) {
  const base = 'projects/' + project + '/press-releases';
  const contact = { city: 'Lyon', contactName: 'Marie Laurent', contactEmail: 'press@slotwise.example.com' };
  const quote = { text: 'We filled four free hours in the first week.', speaker: 'Dana Ortiz', role: 'Owner, Example Salon' };
  async function release(kind, changes) {
    const created = await api.post(base, { kind });
    return api.patch(base + '/' + created.id, { revision: created.revision, ...contact, ...changes });
  }
  const approve = ({ id, contentHash }) => api.post(base + '/' + id + '/approve', { contentHash });

  await release('partnership', { headline: 'Slotwise is the best booking app for salons', body: 'Slotwise works with Example Pay.',
    quotes: [{ ...quote, confirmed: false }] });
  await approve(await release('version', { headline: 'Slotwise 2.0 fills free chairs from a waiting list', releaseDate: '2026-12-15',
    subheading: 'Three people are asked at once, and the first answer gets the visit.', body, quotes: [{ ...quote, confirmed: true }],
    evidence: ['https://slotwise.example.com/features'] }));
  const launch = await release('launch', { headline: 'Slotwise opens to salons in Lyon', releaseDate: '2025-03-10', body,
    quotes: [{ ...quote, confirmed: true }] });
  await approve(launch);
  await api.post(base + '/' + launch.id + '/archive');
}
