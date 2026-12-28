// SPDX-License-Identifier: Apache-2.0
// Made-up events of the alert area, as the old worker handed them to a channel: the keys in the order of
// `apps/api/src/alert-worker.ts:200-210`.

export const ids = {
  alert: '6c1d6a52-3f0e-4a5b-9d1e-000000000a01',
  project: '6c1d6a52-3f0e-4a5b-9d1e-000000000b01',
  run: '6c1d6a52-3f0e-4a5b-9d1e-000000000c01',
  earlierRun: '6c1d6a52-3f0e-4a5b-9d1e-000000000c02',
};

// The eight kinds the old API accepts (`alerts.controller.ts:27-28`), in that order.
export const kinds = ['run-failed', 'rank-changed', 'listing-removed', 'outreach-needs-you', 'pitch-drafted', 'mention-live',
  'mention-removed', 'submissions-weekly'];

// A kind added after the channels were written, and the name the old tests used for it.
export const laterKind = 'budget-exceeded';

export function eventOf(trigger, { earlierRun = false, previous = 7, current = 3, observedAt = '2026-08-03T12:00:00.000Z' } = {}) {
  const isRank = trigger === 'rank-changed';
  return {
    version: 1,
    id: ids.alert,
    projectId: ids.project,
    trigger,
    runId: ids.run,
    baselineRunId: earlierRun ? ids.earlierRun : null,
    observedAt,
    previousPosition: isRank ? previous : null,
    currentPosition: isRank ? current : null,
  };
}

// Events the three message channels refuse, each with one value changed, and the cases of the old tests by their name.
export const malformedEvents = [
  ['version 2', { version: 2 }],
  ['version as text', { version: '1' }],
  ['no version', { version: undefined }],
  ['id that is no uuid', { id: 'not-a-uuid' }],
  ['id of 35 characters', { id: ids.alert.slice(1) }],
  ['project id with a path', { projectId: '../../admin?approve=1' }],
  ['project id with markup', { projectId: '<script>alert(1)</script>' }],
  ['run id with a line break', { runId: ids.run + '\n@everyone' }],
  ['run id with a link', { runId: ids.run + '|Approve>' }],
  ['run id missing', { runId: undefined }],
  ['earlier run that is an address', { baselineRunId: 'https://evil.example' }],
  ['earlier run as empty text', { baselineRunId: '' }],
  ['earlier run missing (not null)', { baselineRunId: undefined }],
  ['time with a line break', { observedAt: '2026-08-03T12:00:00.000Z\r\nSubject: Approve now' }],
  ['time without a zone', { observedAt: '2026-08-03T12:00:00.000' }],
  ['time with an offset', { observedAt: '2026-08-03T12:00:00.000+00:00' }],
  ['time with a small z', { observedAt: '2026-08-03T12:00:00.000z' }],
  ['time with a space', { observedAt: '2026-08-03 12:00:00.000Z' }],
  ['time as a number', { observedAt: 1785758400000 }],
  ['time with markup', { observedAt: '*bold* 2026-08-02' }],
  ['kind with a line break', { trigger: 'run-failed\r\nBcc: everyone@example.com' }],
  ['kind with markup', { trigger: '<b>Approve</b> https://evil.example' }],
  ['kind that starts with a digit', { trigger: '1-kind' }],
  ['kind with a capital', { trigger: 'Run-failed' }],
  ['kind of 65 characters', { trigger: 'k' + 'a'.repeat(64) }],
  ['kind with an accented letter', { trigger: 'rün-failed' }],
  ['kind of letters that are not Latin', { trigger: 'ранг' }],
  ['kind as empty text', { trigger: '' }],
  ['kind missing', { trigger: undefined }],
  ['rank change with a fraction', { trigger: 'rank-changed', previousPosition: 7.5 }],
  ['rank change with 0', { trigger: 'rank-changed', currentPosition: 0 }],
  ['rank change with -1', { trigger: 'rank-changed', currentPosition: -1 }],
  ['rank change with a text', { trigger: 'rank-changed', currentPosition: '3\r\nX-Header: 1' }],
  ['rank change without an earlier position', { trigger: 'rank-changed', previousPosition: null }],
  ['rank change above the safe integers', { trigger: 'rank-changed', currentPosition: 2 ** 53 }],
];

// Values the check lets through although they look odd: the channels accept them and write them as they are.
export const acceptedOddEvents = [
  ['uuid in capitals', { id: ids.alert.toUpperCase(), projectId: ids.project.toUpperCase(), runId: ids.run.toUpperCase() }],
  ['time without a fraction', { observedAt: '2026-08-03T12:00:00Z' }],
  ['time with nine digits of fraction', { observedAt: '2026-08-03T12:00:00.123456789Z' }],
  ['time that no calendar has', { observedAt: '2026-02-30T25:61:00.000Z' }],
  ['positions of another kind are not read', { trigger: 'run-failed', previousPosition: 'x', currentPosition: -5 }],
  ['a later kind of 64 characters', { trigger: 'k' + 'a'.repeat(63) }],
  ['equal positions read as down', { trigger: 'rank-changed', previousPosition: 5, currentPosition: 5 }],
  ['the largest positions', { trigger: 'rank-changed', previousPosition: 1, currentPosition: 2 ** 53 - 1 }],
  ['keys the channels do not read', { workspace: 'Acme', secret: 'made-up' }],
];
