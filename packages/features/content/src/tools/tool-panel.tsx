// SPDX-License-Identifier: Apache-2.0
// The mini-tool of an article: a small calculator or checker the published page runs after the opening paragraph, in a
// frame cut off from the site.
import { sharedKeys } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { type ContentArticle, listProviders, removeContentArticleTool, type ToolWritingJob } from '@ever-pinler/runtime-api-client/api';
import { mutation, query } from '@ever-pinler/runtime-data';
import { createSignal, createUniqueId, Show } from 'solid-js';
import styles from '../content.module.css';
import {
  toolCodeLine,
  toolLine,
  toolPageAddress,
  toolRuns,
  toolWritingLine,
  toolWritingShown,
  toolWritingTokens,
} from '../lib/article-tools.ts';
import { connectedWriters, writingUnderway } from '../lib/writing.ts';
import { text } from '../texts/texts.ts';
import { ToolForm } from './tool-form.tsx';
import { ToolWriter } from './tool-writer.tsx';

function ToolWriting(props: { job: ToolWritingJob }) {
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }) }));
  const line = () => toolWritingLine(props.job, connectedWriters(providers.data() ?? []));
  const tokens = () => toolWritingTokens(props.job);
  return (
    <Show
      when={props.job.state === 'failed'}
      fallback={
        <p class="muted" role="status">
          {line()} {tokens()}
        </p>
      }
    >
      <p class={styles.held}>
        {line()} {props.job.error}
      </p>
      <Show when={tokens()}>{(used) => <p class="muted">{used()}</p>}</Show>
    </Show>
  );
}

interface PanelProps {
  project: string;
  base: string;
  article: ContentArticle;
  onSaved: (article: ContentArticle) => unknown;
  /** Reads the article again. It settles once the article is there. */
  readAgain: () => Promise<unknown>;
}

export function ToolPanel(props: PanelProps) {
  const title = createUniqueId();
  // One of the two forms is open at a time.
  const [open, setOpen] = createSignal<'edit' | 'write'>();
  let heading: HTMLElement | undefined;
  const toggle = (form: 'edit' | 'write') => setOpen(open() === form ? undefined : form);
  /** The form a person was in goes away, so they go on at the title of the part. */
  function close() {
    setOpen(undefined);
    heading?.focus();
  }
  const remove = mutation({
    run: (revision: number) =>
      removeContentArticleTool({ path: { id: props.project, articleId: props.article.id }, query: { revision } }),
    onDone: (saved) => {
      heading?.focus();
      return props.onSaved(saved);
    },
    onFailed: props.readAgain,
  });
  const job = () => props.article.toolWriting;
  const isWriting = () => writingUnderway(job());
  const shownJob = () => {
    const last = job();
    return last && toolWritingShown(last, props.article) ? last : undefined;
  };
  const runs = () => toolRuns(props.article.checks);
  const editLabel = () => {
    if (open() === 'edit') return text('close');
    return props.article.tool ? text('changeTool') : text('addTool');
  };
  return (
    <section class={styles.part} aria-labelledby={title}>
      <h3
        id={title}
        tabindex={-1}
        ref={(element) => {
          heading = element;
        }}
      >
        {text('toolTitle')}
      </h3>
      <Show when={!props.article.tool && !open() && !isWriting()}>
        <ForEditors first missing={text('toolMissing')}>
          <p class="muted">{text('noTool')}</p>
        </ForEditors>
      </Show>
      <Show when={shownJob()}>{(last) => <ToolWriting job={last()} />}</Show>
      <Show when={props.article.tool}>
        {(tool) => (
          <>
            <p class="muted">{toolLine(tool(), props.article.toolOrigin)}</p>
            <Show when={runs()} fallback={<p class="muted">{text('toolHeld')}</p>}>
              <iframe
                class={styles.frame}
                sandbox="allow-scripts"
                src={toolPageAddress(props.project, props.article)}
                title={tool().title}
                height={tool().height}
                referrerpolicy="no-referrer"
              />
            </Show>
            <details class={styles.more}>
              <summary>{toolCodeLine(props.article.toolCharacters ?? 0)}</summary>
              <pre class={`${styles.text} ${styles.code} ${styles.sheet}`} tabindex={0}>
                {tool().html}
              </pre>
            </details>
          </>
        )}
      </Show>
      <ErrorMessage error={remove.error()} />
      <ForEditors>
        <div class={styles.actions}>
          <button type="button" class="text-button" aria-expanded={open() === 'edit' ? 'true' : 'false'} onClick={() => toggle('edit')}>
            {editLabel()}
          </button>
          <Show when={!isWriting()}>
            <button type="button" class="text-button" aria-expanded={open() === 'write' ? 'true' : 'false'} onClick={() => toggle('write')}>
              {open() === 'write' ? text('close') : text('writeTool')}
            </button>
          </Show>
          <Show when={props.article.tool}>
            <button type="button" class="text-button" disabled={remove.working()} onClick={() => remove.start(props.article.revision)}>
              {remove.working() ? text('removingTool') : text('removeTool')}
            </button>
          </Show>
        </div>
      </ForEditors>
      <Show when={open() === 'edit'}>
        <ToolForm
          project={props.project}
          article={props.article}
          onSaved={(saved) => {
            close();
            return props.onSaved(saved);
          }}
          onCancel={close}
          readAgain={props.readAgain}
        />
      </Show>
      <Show when={open() === 'write' && !isWriting()}>
        <ToolWriter
          project={props.project}
          base={props.base}
          article={props.article}
          onStarted={() => {
            close();
            return props.readAgain();
          }}
          onCancel={close}
        />
      </Show>
    </section>
  );
}
