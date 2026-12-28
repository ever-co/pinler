// SPDX-License-Identifier: Apache-2.0
// Which connected service answers a search the page offers.
import type { ConnectionsProvider } from '@ever-pinler/runtime-api-client/api';

type Supplier = Pick<ConnectionsProvider, 'capabilities' | 'configured' | 'enabled'>;

/** The first service that is connected, switched on and able to do it. */
export const supplierFor = <Listed extends Supplier>(suppliers: readonly Listed[], operation: string): Listed | undefined =>
  suppliers.find(({ capabilities, configured, enabled }) => enabled && configured && capabilities.includes(operation));
