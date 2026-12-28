// SPDX-License-Identifier: Apache-2.0
// What every case of the conformance suite draws and measures. Data in the cases is made up and lower case.
import { cleanup, render } from '@solidjs/testing-library';
import type { JSX } from '@solidjs/web';
import { createEffect } from 'solid-js';
import { afterEach, describe, expect, test, vi } from 'vitest';
import type { Cache, Change, ChangeSettings, DataLayer, Query, QuerySettings, ScopeSettings } from '../contract.ts';

export type Body = () => Promise<void>;

/** What a group of cases gets: the layer under test, how to declare a case, and how long to wait for an answer. */
export interface Suite {
  layer: DataLayer;
  check: (name: string, body: Body) => void;
  /** Gathers cases under a heading. */
  group: (name: string, cases: () => void) => void;
  within: { timeout: number };
}

export interface SuiteMode {
  failing?: boolean;
  neverAnswers?: boolean;
  cases?: readonly string[];
}

/**
 * Against a real layer every case must pass. Against the empty layer every case must fail, which shows that no case
 * passes by doing nothing; against a layer broken on purpose, the case of its defect must fail.
 */
export function suiteFor(layer: DataLayer, mode: SuiteMode): Suite {
  const wanted = new Set(mode.cases);
  const declared = new Set<string>();
  const check = (name: string, body: Body) => {
    const isLeftOut = mode.cases !== undefined && !wanted.has(name);
    if (isLeftOut) return;
    declared.add(name);
    if (mode.failing) test.fails(name, body);
    else test(name, body);
  };
  // Runs once every group is declared, so a renamed case is never silently left out.
  if (mode.cases !== undefined) {
    test('every case asked for is in the suite', () => {
      const missing = [...wanted].filter((name) => !declared.has(name));
      expect(missing).toEqual([]);
    });
  }
  afterEach(() => {
    cleanup();
    showPage();
    goOnline();
    vi.restoreAllMocks();
  });
  // With cases picked by name most headings would stay empty, which the runner refuses: the cases go under no heading.
  const group = (name: string, cases: () => void) => {
    if (mode.cases === undefined) describe(name, cases);
    else cases();
  };
  const timeout = mode.neverAnswers ? 300 : 3_000;
  return { layer, check, group, within: { timeout } };
}

export function pause(milliseconds: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, milliseconds));
}

/**
 * A clock that runs as usual and can jump ahead, so a case need not wait 15 real seconds. A layer takes its time from
 * `Date.now`, as the library of the old app did.
 */
export function clock() {
  const real = Date.now.bind(Date);
  let ahead = 0;
  vi.spyOn(Date, 'now').mockImplementation(() => real() + ahead);
  return {
    pass(milliseconds: number) {
      ahead += milliseconds;
    },
  };
}

function tellVisibility() {
  document.dispatchEvent(new Event('visibilitychange', { bubbles: true }));
}

/** The person switches to another tab. */
export function hidePage() {
  Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' });
  tellVisibility();
}

/** The person comes back to the tab, and the window gets the focus. */
export function showPage() {
  Reflect.deleteProperty(document, 'visibilityState');
  tellVisibility();
  window.dispatchEvent(new Event('focus'));
}

export function goOffline() {
  window.dispatchEvent(new Event('offline'));
}

export function goOnline() {
  window.dispatchEvent(new Event('online'));
}

/** Draws `view` inside a scope of the layer. */
export function mount(layer: DataLayer, view: () => JSX.Element, scope: Omit<ScopeSettings, 'children'> = {}) {
  return render(() => <layer.DataScope {...scope}>{view()}</layer.DataScope>);
}

/**
 * A screen that reads one key. The case looks at what it got through `result`, and at every error the screen was given
 * through `errors`.
 */
export function reader<Data>(layer: DataLayer, settings: () => QuerySettings<Data>) {
  let latest: Query<Data> | undefined;
  const errors: unknown[] = [];
  function Reader() {
    const result = layer.query(settings);
    latest = result;
    let shown: unknown = null;
    createEffect(
      () => result.error(),
      (error) => {
        const isNew = Boolean(error) && error !== shown;
        if (isNew) errors.push(error);
        shown = error;
      },
    );
    return <output>{String(result.data() ?? '')}</output>;
  }
  return {
    Reader,
    errors,
    get result(): Query<Data> {
      if (!latest) throw new Error('The reader is not drawn yet.');
      return latest;
    },
  };
}

/** A screen that makes one change. */
export function changer<Input, Answer>(layer: DataLayer, settings: ChangeSettings<Input, Answer>) {
  let latest: Change<Input, Answer> | undefined;
  function Changer() {
    latest = layer.mutation(settings);
    return null;
  }
  return {
    Changer,
    get change(): Change<Input, Answer> {
      if (!latest) throw new Error('The changer is not drawn yet.');
      return latest;
    },
  };
}

/** A part of a screen that holds the cache of its scope. */
export function cacheHolder(layer: DataLayer) {
  let latest: Cache | undefined;
  function Holder() {
    latest = layer.useCache();
    return null;
  }
  return {
    Holder,
    get cache(): Cache {
      if (!latest) throw new Error('The holder is not drawn yet.');
      return latest;
    },
  };
}

interface Call<Data> {
  signal: AbortSignal;
  answer(value: Data): void;
  fail(error: unknown): void;
}

/** What a call throws when its signal ends, as `fetch` does. */
export function endedCall(): DOMException {
  return new DOMException('the call was ended', 'AbortError');
}

/**
 * A read whose calls end when the case says so. As `fetch` in the old client (`lib/client.ts:25`), a call fails with an
 * `AbortError` as soon as its signal ends. With `hearsEnd: false` it does not listen, and may answer late.
 */
export function heldReads<Data>(options: { hearsEnd?: boolean } = {}) {
  const hearsEnd = options.hearsEnd ?? true;
  const calls: Call<Data>[] = [];
  function read(signal: AbortSignal): Promise<Data> {
    return new Promise<Data>((resolve, reject) => {
      calls.push({ signal, answer: resolve, fail: reject });
      if (hearsEnd) signal.addEventListener('abort', () => reject(endedCall()), { once: true });
    });
  }
  return {
    read,
    calls,
    count: () => calls.length,
    /** The call with this number, counted from 1. */
    call(number: number): Call<Data> {
      const found = calls[number - 1];
      if (!found) throw new Error(`There is no call ${number}.`);
      return found;
    },
  };
}

/**
 * A read that counts its calls and answers at once with the next value, the last one again and again. An error among
 * the values is thrown.
 */
export function countedReads<Data>(...values: Array<Data | Error>) {
  let made = 0;
  const read = vi.fn(async (_signal: AbortSignal) => {
    made += 1;
    const value = values[Math.min(made, values.length) - 1];
    if (value instanceof Error) throw value;
    return value as Data;
  });
  return { read, count: () => read.mock.calls.length };
}

export const expectSoon = <Value,>(suite: Suite, look: () => Value) => expect.poll(look, suite.within);
