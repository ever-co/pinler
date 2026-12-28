// SPDX-License-Identifier: Apache-2.0
// The view of a long list for its page: it stands in the address, apart from what a person typed about somebody. That
// stays on the page and is gone with it.
import { createMemo, createSignal } from 'solid-js';
import { type AddressValues, addressOfView, isPersonalFilter, viewFromAddress } from './address.ts';
import type { Column, Filter, View } from './model.ts';

/** `address` is read again when it changes, and `change` writes into it. The pair of `useSearchParams` fits. */
export function createAddressView<Row>(
  columns: readonly Column<Row>[],
  address: Readonly<AddressValues>,
  change: (values: AddressValues) => void,
) {
  const [typed, setTyped] = createSignal<readonly Filter[]>([]);
  const view = createMemo((): View => {
    const kept = viewFromAddress(address, columns);
    return { ...kept, filters: [...kept.filters, ...typed()] };
  });
  function setView(next: View) {
    setTyped(next.filters.filter((filter) => isPersonalFilter(filter, columns)));
    change(addressOfView(next, columns));
  }
  return { view, setView };
}
