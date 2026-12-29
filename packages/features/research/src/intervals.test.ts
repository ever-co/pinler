// SPDX-License-Identifier: Apache-2.0
import { beforeAll, describe, expect, it } from 'vitest';
import { intervalChoices, intervalName, repeatName, usualInterval } from './intervals.ts';
import { researchTexts } from './texts/texts.ts';

beforeAll(() => researchTexts.load());

describe('how often a check repeats', () => {
  it('reads in the largest whole unit', () => {
    const names = [15, 60, 90, 720, 1440, 2880, 10_080, 43_200].map(intervalName);
    expect(names).toEqual([
      'Every 15 minutes',
      'Every hour',
      'Every 90 minutes',
      'Every 12 hours',
      'Every day',
      'Every 2 days',
      'Every week',
      'Every 30 days',
    ]);
  });

  it('says the hour and the day somebody chose', () => {
    expect(repeatName({ intervalMinutes: 1440 })).toBe('Every day');
    expect(repeatName({ intervalMinutes: 1440, at: { time: '08:00' } })).toBe('Every day at 08:00');
    const monday = { intervalMinutes: 10_080, at: { time: '08:00', weekday: 'monday' } } as const;
    expect(repeatName(monday)).toBe('Every week on Monday at 08:00');
  });

  it('is offered with a day chosen', () => {
    const offered = intervalChoices();
    expect(offered.map(({ label }) => label)).toEqual(['Hour', 'Day', 'Week', '30 days']);
    expect(offered.some(({ value }) => value === usualInterval)).toBe(true);
  });
});
