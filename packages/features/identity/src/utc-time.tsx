// SPDX-License-Identifier: Apache-2.0
import { text } from './texts/texts.ts';

const format = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' });

/** A moment as the account pages name it, the same for everybody who reads it. */
export function UtcTime(props: { value: string }) {
  return <time datetime={props.value}>{text('utcTime', { time: format.format(new Date(props.value)) })}</time>;
}
