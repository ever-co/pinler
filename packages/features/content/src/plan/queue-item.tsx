// SPDX-License-Identifier: Apache-2.0
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Field } from '@ever-pinler/kit-ui';
import {
  type ContentArticle,
  type ContentHeadlineUpdate,
  type ContentQueue,
  declineContentHeadline,
  type HeadlineSource,
  updateContentHeadline,
} from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { safeUrl } from '@ever-pinler/runtime-strings';
import { createSignal, Show, untrack } from 'solid-js';
import { NewArticle } from '../articles/new-article.tsx';
import styles from '../content.module.css';
import { focusWhenShown } from '../focus.ts';
import { valuesOf } from '../forms.ts';
import { reportsOn, sourceLinkLabel } from '../lib/headlines.ts';
import { usePlanRefresh } from '../refresh.ts';
import { text } from '../texts/texts.ts';
import { WriteArticle } from '../writing/write-article.tsx';
import { WritingStatus } from '../writing/writing-status.tsx';

type Item = ContentQueue['items'][number];

/** The news story or the video the article will be about. */
function StoryLine(props: { source: HeadlineSource }) {
  return (
    <p class={styles.facts}>
      {reportsOn(props.source)}.{' '}
      <Show when={safeUrl(props.source.url)}>
        {(address) => (
          <a class="text-link" href={address()} target="_blank" rel="noreferrer">
            {sourceLinkLabel(props.source)}
          </a>
        )}
      </Show>
    </p>
  );
}

interface FormProps {
  item: Item;
  waiting: boolean;
  onSave: (change: ContentHeadlineUpdate) => void;
}

function HeadlineForm(props: FormProps) {
  // What the form opened with: the queue is read again while a model writes, and that changes nothing typed here.
  const opened = untrack(() => props.item);
  const focusFirst = focusWhenShown();
  function submit(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault();
    const value = valuesOf(event.currentTarget);
    props.onSave({ headline: value('headline'), slug: value('slug'), brief: value('brief') || null });
  }
  return (
    <form class={styles.draft} onSubmit={submit}>
      <Field label={text('headlineField')}>
        {(control) => <input id={control.id} ref={focusFirst} name="headline" required maxlength={160} defaultValue={opened.headline} />}
      </Field>
      <Field label={text('slugField')}>
        {(control) => (
          <input id={control.id} name="slug" required maxlength={100} pattern="[a-z0-9]+(-[a-z0-9]+)*" defaultValue={opened.slug} />
        )}
      </Field>
      <Field label={text('briefField')} note={text('optional')}>
        {(control) => (
          <textarea
            id={control.id}
            name="brief"
            class={styles.prose}
            rows={3}
            maxlength={5000}
            placeholder={text('briefExample')}
            defaultValue={opened.brief ?? ''}
            aria-describedby={control.describedBy}
          />
        )}
      </Field>
      <div class={styles.actions}>
        <button type="submit" class="primary" disabled={props.waiting}>
          {text('saveHeadline')}
        </button>
      </div>
    </form>
  );
}

/** The address of the article, and what is special about its place in the queue. */
function lineOf({ slug, prioritized, state }: Item): string {
  const parts = [`/${slug}`];
  if (prioritized) parts.push(text('goesFirst'));
  if (state === 'writing') parts.push(text('beingWritten'));
  return parts.join(' · ');
}

interface ItemProps {
  project: string;
  base: string;
  item: Item;
  editing: boolean;
  onEdit: (open: boolean) => void;
  /** Hears of the article a person handed in for this headline, which leaves the queue. */
  onArticle: (article: string) => void;
}

export function QueueItem(props: ItemProps) {
  const refresh = usePlanRefresh(() => props.project);
  const path = () => ({ id: props.project, headlineId: props.item.id });
  const [adding, setAdding] = createSignal(false);
  let editButton: HTMLButtonElement | undefined;
  let title: HTMLElement | undefined;
  const change = mutation({
    run: (body: ContentHeadlineUpdate) => updateContentHeadline({ path: path(), body }),
    onDone: () => {
      if (props.editing) editButton?.focus();
      props.onEdit(false);
      return refresh();
    },
  });
  const decline = mutation({ run: () => declineContentHeadline({ path: path() }), onDone: refresh });
  const waiting = () => change.working() || decline.working();
  // One form of a headline is open at a time.
  function toggleArticle() {
    props.onEdit(false);
    setAdding(!adding());
  }
  function leaveQueue(article: ContentArticle) {
    setAdding(false);
    props.onArticle(article.id);
  }
  /** The buttons go away while a model writes, so the person goes on at the headline. */
  function startWriting() {
    setAdding(false);
    title?.focus();
  }
  function toggleEdit() {
    setAdding(false);
    props.onEdit(!props.editing);
  }
  return (
    <li class={`${styles.entry} ${styles.queued}`}>
      <span
        class={`${styles.position} ${props.item.prioritized ? styles.first : ''}`}
        role="img"
        aria-label={text('position', { position: props.item.position })}
      >
        {props.item.position}
      </span>
      <div class={styles.about}>
        <h3
          tabindex={-1}
          ref={(element) => {
            title = element;
          }}
        >
          {props.item.headline}
        </h3>
        <p class={styles.facts}>{lineOf(props.item)}</p>
        <Show when={props.item.source}>{(source) => <StoryLine source={source()} />}</Show>
        <Show when={props.item.brief}>{(brief) => <p class={styles.brief}>{brief()}</p>}</Show>
        <WritingStatus job={props.item.writing} />
      </div>
      <ForEditors>
        <Show when={props.item.state !== 'writing'}>
          <div class={styles.actions}>
            <button type="button" disabled={waiting()} onClick={() => change.start({ prioritized: !props.item.prioritized })}>
              {props.item.prioritized ? text('writeInTurn') : text('writeFirst')}
            </button>
            <button type="button" class="text-button" aria-expanded={adding() ? 'true' : 'false'} onClick={toggleArticle}>
              {adding() ? text('close') : text('addArticle')}
            </button>
            <button
              type="button"
              class="text-button"
              ref={(element) => {
                editButton = element;
              }}
              aria-expanded={props.editing ? 'true' : 'false'}
              onClick={toggleEdit}
            >
              {props.editing ? text('close') : text('edit')}
            </button>
            <button type="button" class="text-button" disabled={waiting()} onClick={() => decline.start()}>
              {text('remove')}
            </button>
          </div>
        </Show>
      </ForEditors>
      <ErrorMessage error={change.error() ?? decline.error()} />
      <Show when={adding()}>
        <WriteArticle project={props.project} base={props.base} headline={props.item.id} onStarted={startWriting} />
        <NewArticle project={props.project} headline={props.item} onSaved={leaveQueue} />
      </Show>
      <Show when={props.editing}>
        <HeadlineForm item={props.item} waiting={waiting()} onSave={(body) => change.start(body)} />
      </Show>
    </li>
  );
}
