// SPDX-License-Identifier: Apache-2.0
// The conformance suite of the data layer: what the screens of the old app relied on, one case per habit, each naming
// the place of the old app it comes from (`apps/web/src/components/` on the branch `old`).
import type { DataLayer } from '../contract.ts';
import { cacheCases } from './cache.tsx';
import { changeCases } from './changes.tsx';
import { pollingCases } from './polling.tsx';
import { readCases } from './reads.tsx';
import { scopeCases } from './scopes.tsx';
import { suiteFor } from './tools.tsx';

export interface SuiteOptions {
  /** Every case declared must fail: the layer under test is broken on purpose. */
  failing?: boolean;
  /** The layer never answers, as the empty one, so its cases may give up early. */
  neverAnswers?: boolean;
  /** Declares only the cases of these names. Each name must be the name of a case. */
  cases?: readonly string[];
}

/** Declares every case for `layer`, or the ones named. Call it at the top of a test file. */
export function dataLayerSuite(layer: DataLayer, options: SuiteOptions = {}) {
  const suite = suiteFor(layer, options);
  readCases(suite);
  cacheCases(suite);
  pollingCases(suite);
  changeCases(suite);
  scopeCases(suite);
}
