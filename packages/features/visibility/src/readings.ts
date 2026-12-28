// SPDX-License-Identifier: Apache-2.0
import type { PageReadingView } from '@ever-pinler/runtime-api-client/api';
import { text } from './texts/texts.ts';

const day = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeZone: 'UTC' });

/** What a cited page says of itself, or why it could not be read. */
export function readingOf(reading: PageReadingView): string {
  const read = day.format(new Date(reading.readAt));
  if (reading.state === 'gone') return text('pageGone', { day: read });
  if (reading.state === 'failed') return text('pageFailed', { day: read });
  const published = reading.publishedAt ? day.format(new Date(reading.publishedAt)) : undefined;
  if (published && reading.author) return text('pageBy', { day: published, author: reading.author });
  if (published) return text('pagePublished', { day: published });
  return reading.author ? text('pageAuthor', { author: reading.author }) : text('pageRead', { day: read });
}
