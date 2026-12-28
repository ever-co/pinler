// SPDX-License-Identifier: Apache-2.0
// Proves that no case of the suite passes by doing nothing: against the empty layer every one of them fails.
import { emptyLayer } from './conformance/empty.tsx';
import { dataLayerSuite } from './conformance/suite.ts';

dataLayerSuite(emptyLayer, { failing: true, neverAnswers: true });
