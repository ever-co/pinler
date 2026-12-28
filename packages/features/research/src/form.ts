// SPDX-License-Identifier: Apache-2.0
/** What a person has chosen and filled in to ask for one run: the supplier, its operation and the input it takes. */
import type { ConnectionsProvider, Run } from '@ever-pinler/runtime-api-client/api';
import { createMemo, createSignal } from 'solid-js';
import { fieldsOf, type Input, inputOf, suppliersOf, type Values, valuesOf } from './labels.ts';
import type { Check } from './price.tsx';

/** A form over the suppliers of the workspace. It starts with the input of the run before, when there is one. */
export function researchForm(providers: () => readonly ConnectionsProvider[], before: () => Run | undefined = () => undefined) {
  const [picked, setPicked] = createSignal<string>();
  const [pickedOperation, setPickedOperation] = createSignal<string>();
  const [typed, setTyped] = createSignal<Values>();
  const suppliers = createMemo(() => suppliersOf(providers()));
  const ready = () => suppliers().filter((provider) => provider.configured);
  const supplier = () => {
    const wanted = picked() ?? before()?.providerId;
    return ready().find((provider) => provider.id === wanted) ?? ready()[0];
  };
  const capability = () => {
    const offered = supplier()?.capabilities ?? [];
    const wanted = pickedOperation() ?? before()?.capability;
    return offered.find((operation) => operation === wanted) ?? offered[0] ?? '';
  };
  const fields = () => fieldsOf(supplier(), capability());
  const values = (): Values => {
    const own = typed();
    if (own) return own;
    const run = before();
    const isSame = run && run.providerId === supplier()?.id && run.capability === capability();
    return isSame ? valuesOf(fields(), run.input) : {};
  };
  const input = (): Input => inputOf(fields(), values());
  return {
    suppliers,
    /** The suppliers that can run now. */
    ready,
    supplier,
    capability,
    fields,
    values,
    input,
    /** What a run would be asked, once everything it needs is there. */
    request: (): Check | undefined => {
      const made = input();
      const provider = supplier();
      if (made.kind !== 'ready' || !provider) return undefined;
      return { providerId: provider.id, capability: capability(), input: made.input };
    },
    pickSupplier(id: string) {
      setPicked(id);
      setPickedOperation(undefined);
      setTyped({});
    },
    pickOperation(operation: string) {
      setPickedOperation(operation);
      setTyped({});
    },
    type(name: string, value: string) {
      setTyped({ ...values(), [name]: value });
    },
  };
}

export type ResearchForm = ReturnType<typeof researchForm>;
