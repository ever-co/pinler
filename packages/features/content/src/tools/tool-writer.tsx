// SPDX-License-Identifier: Apache-2.0
// Pinler writes the mini-tool from one line with a model the workspace connected. It starts only after the person has
// read what this very request uses, and the tool comes back as a version to approve.
import { ErrorMessage, Field, LoadingRows } from '@ever-pinler/kit-ui';
import {
  type ContentArticle,
  priceContentArticleTool,
  type WriteArticleToolInput,
  writeContentArticleTool,
} from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { createSignal, Show, untrack } from 'solid-js';
import styles from '../content.module.css';
import { focusWhenShown } from '../focus.ts';
import { valuesOf } from '../forms.ts';
import { toolLimits } from '../lib/article-tools.ts';
import { requestKeys } from '../lib/request-keys.ts';
import { beforeStartLine, monthIsFull } from '../lib/writing.ts';
import { text } from '../texts/texts.ts';
import { ConnectWriter, WriterPicker, writerChoice } from '../writing/writers.tsx';

interface WriterProps {
  project: string;
  article: ContentArticle;
  onStarted: () => unknown;
  onCancel: () => void;
}

interface ConfirmProps {
  price: string;
  name: string;
  waiting: boolean;
  /** The limit of the month keeps it from starting. */
  full: boolean;
  onConfirm: () => void;
  onChange: () => void;
}

/** What the request uses. Only the button here starts it. */
function Confirm(props: ConfirmProps) {
  const focusFirst = focusWhenShown();
  return (
    // biome-ignore lint/a11y/useSemanticElements: a fieldset would need a legend a reader hears twice.
    <div role="group" class={styles.ask} aria-label={text('toolPriceTitle')} tabindex={-1} ref={focusFirst}>
      <p class={styles.price}>{props.price}</p>
      <div class={styles.actions}>
        <button type="button" class="primary" disabled={props.waiting || props.full} onClick={() => props.onConfirm()}>
          {props.waiting ? text('asking') : text('writeWith', { name: props.name })}
        </button>
        <button type="button" class="text-button" disabled={props.waiting} onClick={() => props.onChange()}>
          {text('changeDescription')}
        </button>
      </div>
    </div>
  );
}

function AskForm(props: WriterProps & { writers: ReturnType<typeof writerChoice>; writer: { id: string; name: string } }) {
  const path = () => ({ id: props.project, articleId: props.article.id });
  const before = untrack(() => props.article.toolWriting?.description ?? '');
  const focusFirst = focusWhenShown();
  const clicks = requestKeys();
  const [asked, setAsked] = createSignal<WriteArticleToolInput>();
  let description: HTMLTextAreaElement | undefined;
  const price = mutation({
    run: (input: WriteArticleToolInput) => priceContentArticleTool({ path: path(), query: input }),
    onDone: (_price, input) => setAsked(input),
  });
  const write = mutation({
    run: (input: WriteArticleToolInput) => writeContentArticleTool({ path: path(), body: input, requestKey: clicks.of(input) }),
    onDone: (_job, input) => {
      clicks.confirm(input);
      return props.onStarted();
    },
  });
  const isFixed = () => price.working() || asked() !== undefined;
  function submit(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault();
    if (isFixed()) return;
    price.start({ writerId: props.writer.id, description: valuesOf(event.currentTarget)('description') });
  }
  function change() {
    write.reset();
    price.reset();
    setAsked(undefined);
    requestAnimationFrame(() => description?.focus());
  }
  return (
    <form class={`${styles.draft} ${styles.sheet}`} aria-label={text('writeTool')} onSubmit={submit}>
      <Field label={text('toolDescription')} note={text('toolDescriptionNote', { most: toolLimits.description })}>
        {(control) => (
          <textarea
            id={control.id}
            ref={(element) => {
              description = element;
              focusFirst(element);
            }}
            name="description"
            class={styles.prose}
            required
            rows={2}
            maxlength={toolLimits.description}
            placeholder={text('toolDescriptionExample')}
            readonly={isFixed()}
            defaultValue={before}
            aria-describedby={control.describedBy}
          />
        )}
      </Field>
      <WriterPicker writers={props.writers} disabled={isFixed()} />
      <p class="muted">{text('toolWriterIntro', { name: props.writer.name })}</p>
      <ErrorMessage error={write.error() ?? price.error()} />
      <Show
        when={asked()}
        fallback={
          <div class={styles.actions}>
            <button type="submit" disabled={price.working()}>
              {price.working() ? text('readingPrice') : text('toolPrice')}
            </button>
            <button type="button" class="text-button" onClick={() => props.onCancel()}>
              {text('cancel')}
            </button>
          </div>
        }
      >
        {(input) => (
          <Show when={price.answer()}>
            {(found) => (
              <Confirm
                price={beforeStartLine(found())}
                full={monthIsFull(found().month)}
                name={props.writer.name}
                waiting={write.working()}
                onConfirm={() => write.start(input())}
                onChange={change}
              />
            )}
          </Show>
        )}
      </Show>
    </form>
  );
}

export function ToolWriter(props: WriterProps & { base: string }) {
  const writers = writerChoice();
  return (
    <Show when={!writers.pending()} fallback={<LoadingRows label={text('loadingWriters')} rows={1} />}>
      <Show
        when={writers.chosen()}
        fallback={
          <ConnectWriter base={props.base} before={text('toolNeedsWriter')} after={text('toolComeBack')} error={writers.error()} />
        }
      >
        {(writer) => <AskForm {...props} writers={writers} writer={writer()} />}
      </Show>
    </Show>
  );
}
