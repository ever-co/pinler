// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { campaignBrief, copiedNote, copyButton, entryStages, othersOf } from './all-projects-labels.ts';
import { submissionsTexts } from './texts/texts.ts';

beforeAll(() => submissionsTexts.load());
test('the report of all projects says each one in a line, and a copy names the projects it reached', () => {
  const entries = { prepared: 5, sending: 0, needsYou: 1, sent: 2, accepted: 0, listed: 1, closed: 0, open: 4 };
  expect(entryStages(entries)).toBe('5 prepared, 2 sent, 1 listed, 1 waiting on you');
  expect(campaignBrief(null)).toBe('No submission plan yet');
  const campaign = { goal: 'fit' as const, size: 4, paceCount: 3, pacePer: 'day' as const, paused: false, proposed: 0, approved: 3, dropped: 1 };
  expect(campaignBrief(campaign)).toBe('3 of 4 targets approved, up to 3 entries a day');
  expect(campaignBrief({ ...campaign, paceCount: 1, pacePer: 'week', paused: true })).toBe('3 of 4 targets approved, up to 1 entry a week, paused');
  const lines = [
    { projectId: 'harbor-cafe', name: 'Harbor Cafe', domain: 'harbor-cafe.example.com', entries, campaign },
    { projectId: 'green-bikes', name: 'Green Bikes', domain: 'green-bikes.example.com', entries, campaign: null },
    { projectId: 'tide-tables', name: 'Tide Tables', domain: 'tide-tables.example.com', entries, campaign: null },
  ];
  expect(othersOf(lines, 'harbor-cafe').map((line) => line.projectId)).toEqual(['green-bikes', 'tide-tables']);
  expect(copyButton(0)).toBe('Copy the plan');
  expect(copyButton(1)).toBe('Copy to 1 project');
  expect(copyButton(2)).toBe('Copy to 2 projects');
  const one = { copies: [{ projectId: 'green-bikes', proposed: 1, dropped: 1 }] };
  expect(copiedNote(one, lines)).toBe('Copied to Green Bikes. 1 destination proposed.');
  const two = { copies: [{ projectId: 'green-bikes', proposed: 3, dropped: 1 }, { projectId: 'tide-tables', proposed: 2, dropped: 0 }] };
  expect(copiedNote(two, lines)).toBe('Copied to 2 projects: Green Bikes, Tide Tables. 5 destinations proposed.');
});
