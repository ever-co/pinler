// SPDX-License-Identifier: Apache-2.0
import { type MutateOptions, MutationObserver } from '@tanstack/query-core';
import { createSignal, onSettled } from 'solid-js';
import { useClient } from './cache.tsx';
import type { Change, ChangeSettings, Outcome } from './contract.ts';

function optionsOf<Input, Answer>(outcome?: Outcome<Input, Answer>): MutateOptions<Answer, unknown, Input> | undefined {
  if (!outcome) return undefined;
  return {
    onSuccess: (answer, input) => void outcome.onDone?.(answer, input),
    onError: (error, input) => void outcome.onFailed?.(error, input),
  };
}

/** A change a person makes, once per click and never repeated by itself. */
export function mutation<Input = void, Answer = unknown>(
  settings: ChangeSettings<Input, Answer>,
): Change<Input, Answer> {
  // What these return is awaited: the change counts as working until it has settled, as the old screens expect.
  const observer = new MutationObserver<Answer, unknown, Input>(useClient(), {
    mutationFn: (input) => settings.run(input),
    onMutate: (input) => settings.onStart?.(input),
    onSuccess: (answer, input) => settings.onDone?.(answer, input),
    onError: (error, input) => settings.onFailed?.(error, input),
    onSettled: (answer, error, input) => settings.onSettled?.(answer, error, input),
  });
  const [state, setState] = createSignal(observer.getCurrentResult());
  onSettled(() => observer.subscribe((next) => setState(() => next)));
  return {
    start: (input, outcome) => void observer.mutate(input, optionsOf(outcome)).catch(() => undefined),
    run: (input) => observer.mutate(input),
    working: () => state().isPending,
    succeeded: () => state().isSuccess,
    failed: () => state().isError,
    error: () => state().error,
    answer: () => state().data,
    input: () => state().variables,
    reset: () => observer.reset(),
  };
}
