// SPDX-License-Identifier: Apache-2.0
import { compose } from '@ever-pinler/contract-feature';
import { expect, test } from 'vitest';
import { contentFeature } from './index.ts';

test('the feature fits the contract on its own', () => {
  expect(compose([contentFeature]).features).toEqual([contentFeature]);
});
