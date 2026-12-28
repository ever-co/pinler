// SPDX-License-Identifier: Apache-2.0
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, test } from 'vitest';
import { userEvent } from 'vitest/browser';
import NativeGroup from './native.tsx';

afterEach(cleanup);

// The browser engine picks the option and opens the disclosure itself, as it does for a person.
test('a choice in the native select is taken by the page', async () => {
  render(() => <NativeGroup />);
  const select = screen.getByLabelText('Reporting period');
  await userEvent.selectOptions(select, 'Last 90 days');
  expect((select as HTMLSelectElement).value).toBe('90');
  expect(screen.getByText('Showing Last 90 days.')).toBeTruthy();
});

test('a click on the summary opens the details and a second click closes them', async () => {
  render(() => <NativeGroup />);
  const summary = screen.getByText('Show the recorded answer');
  const details = summary.closest('details');
  expect(details?.open).toBe(false);
  await userEvent.click(summary);
  expect(details?.open).toBe(true);
  expect(details?.querySelector('pre')?.checkVisibility()).toBe(true);
  await userEvent.click(summary);
  expect(details?.open).toBe(false);
});
