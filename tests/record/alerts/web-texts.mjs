// SPDX-License-Identifier: Apache-2.0
// T907: the texts the old web workspace shows for an alert (`apps/web/src/lib/alerts.ts`): its headline, where it came
// from, and whether it opens Mentions or Submissions. Node reads the TypeScript file of the old code as it stands.
import { caseFile } from './messages.mjs';
import { kinds, laterKind } from './events.mjs';

const plain = { trigger: 'run-failed', previousPosition: null, currentPosition: null, providerId: 'rank-evidence',
  capability: 'rank', scheduleId: null };
const ownCapabilities = { 'listing-removed': 'listing-check', 'outreach-needs-you': 'outreach-reply', 'pitch-drafted': 'pitch-draft',
  'mention-live': 'placement-check', 'mention-removed': 'placement-check', 'submissions-weekly': 'submission-digest' };

function alertOf(trigger, change = {}) {
  const own = ownCapabilities[trigger];
  const origin = own ? { providerId: 'pinler', capability: own } : {};
  const positions = trigger === 'rank-changed' ? { previousPosition: 3, currentPosition: 7 } : {};
  return { ...plain, trigger, ...origin, ...positions, ...change };
}

const alerts = [
  ...[...kinds, laterKind].map((trigger) => ['kind ' + trigger, alertOf(trigger)]),
  ['kind written with a capital', alertOf('Rank-changed')],
  ['kind empty', alertOf('')],
  ['a failed run from a schedule', alertOf('run-failed', { scheduleId: 'f0000000-0000-4000-8000-000000000001' })],
  ['a failed run with an empty schedule id', alertOf('run-failed', { scheduleId: '' })],
  ['a failed run of a provider with a name that is not Latin', alertOf('run-failed', { providerId: 'поиск', capability: 'ранг' })],
  ['a failed run with an empty provider and capability', alertOf('run-failed', { providerId: '', capability: '' })],
  ['a rank move without positions', alertOf('rank-changed', { previousPosition: null, currentPosition: null })],
  ['a rank move from 1 to 2147483647', alertOf('rank-changed', { previousPosition: 1, currentPosition: 2147483647 })],
  ['a rank move from 0 to 1.5', alertOf('rank-changed', { previousPosition: 0, currentPosition: 1.5 })],
  ['a rank move from a schedule', alertOf('rank-changed', { scheduleId: 'f0000000-0000-4000-8000-000000000001' })],
  ['a listing removal from a schedule keeps its own source', alertOf('listing-removed', { scheduleId: 'f0000000-0000-4000-8000-000000000001' })],
  ['a weekly summary with the provider of a run', alertOf('submissions-weekly', { providerId: 'rank-evidence', capability: 'rank' })],
];

export async function webTextFiles(tools) {
  const texts = await tools.old('apps/web/src/lib/alerts.ts');
  const lines = alerts.map(([name, alert]) => ({
    name,
    input: [alert],
    output: { headline: texts.alertHeadline(alert), source: texts.alertSource(alert), opensMentions: texts.opensMentions(alert.trigger),
      linksToSubmissions: texts.linksToSubmissions(alert.trigger) },
  }));
  tools.file('web-texts.json', caseFile(['apps/web/src/lib/alerts.ts', 'apps/web/tests/alerts.test.mjs'], [
    'What the old web workspace writes for one alert of the inbox: `headline` (`alertHeadline`), `source` (`alertSource`),',
    'and the two choices of where it leads (`opensMentions`, `linksToSubmissions`, which read only the kind). The provider of',
    'the old unit test is replaced by the made-up `rank-evidence`; its cases are the eight kinds below with that provider.',
  ], lines));
  return { 'web-texts': lines.length };
}
