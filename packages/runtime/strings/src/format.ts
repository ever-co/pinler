// SPDX-License-Identifier: Apache-2.0
const nothing = '—';

export type Moment = Date | string | number | null | undefined;

/**
 * Dates and numbers written one way. The old screens wrote some in fixed English (`'en'` and `'en-US'`, the same
 * forms) and others in the language of the browser; each screen keeps the one it had.
 */
export interface Formats {
  /**
   * A moment as `Date.prototype.toLocaleString` writes it: date and time when the options name no part, else only
   * the parts they name. A missing or broken one shows as a long dash.
   */
  moment(value: Moment, options?: Intl.DateTimeFormatOptions): string;
  number(value: number | bigint, options?: Intl.NumberFormatOptions): string;
}

function timeOf(value: Moment): Date | undefined {
  const isMissing = value === null || value === undefined || value === '';
  if (isMissing) return undefined;
  const time = new Date(value);
  if (Number.isNaN(time.getTime())) return undefined;
  return time;
}

function formatsIn(language: string | undefined): Formats {
  return {
    moment(value, options) {
      const time = timeOf(value);
      if (!time) return nothing;
      return time.toLocaleString(language, options);
    },
    number(value, options) {
      return new Intl.NumberFormat(language, options).format(value);
    },
  };
}

/** The forms of American English whatever the browser says, as counts and dates in sentences were shown. */
export const inEnglish = formatsIn('en-US');

/** The forms of the language the browser asks for, as the times of lists and logs were shown. */
export const inBrowserLanguage = formatsIn(undefined);

/** A moment in the language of the browser, medium date and short time. A missing or broken one shows as a long dash. */
export function displayTime(value: string | null): string {
  return inBrowserLanguage.moment(value, { dateStyle: 'medium', timeStyle: 'short' });
}
