// SPDX-License-Identifier: Apache-2.0
import type { SettingsCheck } from '@ever-pinler/runtime-api-client/platform';
import { expect, test } from 'vitest';
import { type PluginState, stateOf } from './part-state.ts';

const waiting: SettingsCheck = { state: 'waiting', message: null };
const passed: SettingsCheck = { state: 'passed', message: null };
const failed: SettingsCheck = { state: 'failed', message: 'The key was refused.' };

test.each<[on: boolean, configured: boolean, check: SettingsCheck | null, state: PluginState]>([
  [false, true, null, 'off'],
  [false, true, passed, 'off'],
  [false, true, failed, 'check-failed'],
  [true, false, null, 'needs-setup'],
  [true, true, null, 'ready'],
  [true, true, passed, 'ready'],
  [true, true, waiting, 'checking'],
  [true, true, failed, 'check-failed'],
])('on %s, configured %s, check %j: %s', (on, configured, check, state) => {
  expect(stateOf({ on, configured, check })).toBe(state);
});
