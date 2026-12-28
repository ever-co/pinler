// SPDX-License-Identifier: Apache-2.0
// Proves the suite tells a defect apart: the layer of the app, broken on purpose in one habit, fails the case of it.
import { describe } from 'vitest';
import { brokenLayers } from './conformance/broken.tsx';
import { dataLayerSuite } from './conformance/suite.ts';
import type { DataLayer } from './contract.ts';
import { DataScope, mutation, query, useCache } from './index.ts';

const layer: DataLayer = { DataScope, query, mutation, useCache };

for (const [index, broken] of brokenLayers(layer).entries()) {
  describe(`broken layer ${index + 1}`, () => {
    dataLayerSuite(broken.layer, { failing: true, cases: broken.cases });
  });
}
