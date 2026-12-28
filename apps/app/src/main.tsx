// SPDX-License-Identifier: Apache-2.0
import '@ever-pinler/kit-ui/styles.css';
import { startApp } from '@ever-pinler/shell';
import { readFeatures } from './features.ts';

const root = document.getElementById('app');
if (!root) throw new Error('The entry page has no element for the app.');
await startApp(root, await readFeatures());
