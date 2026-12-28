// SPDX-License-Identifier: Apache-2.0
// The data layer of the app keeps every habit the screens of the old app relied on.
import { dataLayerSuite } from './conformance/suite.ts';
import type { DataLayer } from './contract.ts';
import { DataScope, mutation, query, useCache } from './index.ts';

const layer: DataLayer = { DataScope, query, mutation, useCache };

dataLayerSuite(layer);
