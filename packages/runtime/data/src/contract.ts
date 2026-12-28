// SPDX-License-Identifier: Apache-2.0
// What a screen can rely on when it reads and changes data. The conformance suite holds every implementation to it.
import type { JSX } from '@solidjs/web';

/** The name of what a screen read, from the general to the special: `['runs', projectId]`. */
export type Key = readonly unknown[];

/** Milliseconds until the next read, or `false` for none. */
export type Pause = number | false;

export interface QuerySettings<Data> {
  key: Key;
  /** Fetches the data. The signal ends the call when nobody looks at the data any more. */
  read: (signal: AbortSignal) => Promise<Data>;
  /** Nothing is read while this is `false`, unless the screen asks with `readAgain`. */
  when?: boolean;
  /** How long the data counts as fresh, in milliseconds. The scope decides without it. */
  freshFor?: number;
  /** Reads again after a pause. A function decides from what was just read, or from the error of that read. */
  poll?: Pause | ((data: Data | undefined, error: unknown) => Pause);
  /** Keeps the data of the last key on the screen until the new one is there. */
  keepPrevious?: boolean;
}

export interface Query<Data> {
  data(): Data | undefined;
  /** What the last read threw, as it threw it. Nothing once a read succeeded again. */
  error(): unknown;
  /**
   * True until the first answer, good or bad, also while nothing may be read. False while `previous()` shows the data
   * of the key before.
   */
  pending(): boolean;
  /** True while the first read is under way. */
  loading(): boolean;
  succeeded(): boolean;
  failed(): boolean;
  /** True during every call, the first one and later ones. */
  reading(): boolean;
  /** True while the data shown belongs to the key before, kept by `keepPrevious`. */
  previous(): boolean;
  /**
   * When the data shown was read or written, in milliseconds since 1970; 0 before that, and while `previous()` shows the
   * data of the key before.
   */
  readAt(): number;
  /** Reads now, also when the data is fresh. */
  readAgain(): void;
}

/**
 * What one start of a change does when it ends, as long as its screen is still there and no later start or run came:
 * after a second click, only the end of the latest start runs its outcome. The settings' own steps run for each.
 */
export interface Outcome<Input, Answer> {
  onDone?: (answer: Answer, input: Input) => unknown;
  onFailed?: (error: unknown, input: Input) => unknown;
}

export interface ChangeSettings<Input, Answer> {
  run: (input: Input) => Promise<Answer>;
  /** Runs before the call, for example to take an old notice away. The call waits for it. */
  onStart?: (input: Input) => unknown;
  /** Runs also when the person has left the screen meanwhile. The change counts as working until it has settled. */
  onDone?: (answer: Answer, input: Input) => unknown;
  /** Like `onDone`, for a failure. */
  onFailed?: (error: unknown, input: Input) => unknown;
  /** Runs after `onDone` or `onFailed`, whichever came. */
  onSettled?: (answer: Answer | undefined, error: unknown, input: Input) => unknown;
}

export interface Change<Input, Answer> {
  /** Starts the change. A failure shows in `error()`. */
  start(input: Input, outcome?: Outcome<Input, Answer>): void;
  /** Starts the change and hands over its outcome, a failure included. */
  run(input: Input): Promise<Answer>;
  working(): boolean;
  succeeded(): boolean;
  failed(): boolean;
  error(): unknown;
  answer(): Answer | undefined;
  /** What the change under way, or the last one, was started with. */
  input(): Input | undefined;
  /** Forgets the last outcome. */
  reset(): void;
}

export interface Cache {
  /**
   * Marks everything whose name begins with `key` as old. What is on the screen is read again at once; the promise ends
   * when those reads have ended. It never fails: a read that fails shows on its screen, and a change that waits for it
   * still succeeded.
   */
  invalidate(key: Key): Promise<void>;
  /**
   * Keeps a value under exactly this name, for a change the person just made. In the workspace it counts as fresh;
   * outside it, it is old at once, and a scope that keeps nothing forgets it unless a screen reads that name.
   */
  write<Data>(key: Key, value: Data | ((previous: Data | undefined) => Data | undefined)): void;
  /** What is kept under exactly this name, without reading. */
  peek<Data>(key: Key): Data | undefined;
  /** Forgets everything whose name begins with `key`. */
  remove(key: Key): void;
  /** Forgets everything. */
  clear(): void;
}

export interface ScopeSettings {
  /**
   * A page outside the workspace frame (print, shared and invitation pages): what it read is old at once and read again
   * when the window gets the focus.
   */
  outsideWorkspace?: boolean;
  /** Forgets what a screen read as soon as it leaves. For pages opened with a token in the link. Implies the above. */
  keepNothing?: boolean;
  children: JSX.Element;
}

/** Everything a screen imports from the data layer. */
export interface DataLayer {
  DataScope: (props: ScopeSettings) => JSX.Element;
  query: <Data>(settings: () => QuerySettings<Data>) => Query<Data>;
  mutation: <Input = void, Answer = unknown>(settings: ChangeSettings<Input, Answer>) => Change<Input, Answer>;
  useCache: () => Cache;
}
