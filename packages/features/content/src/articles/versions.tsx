// SPDX-License-Identifier: Apache-2.0
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { type ContentArticle, listContentArticleVersions, restoreContentArticleVersion } from '@ever-pinler/runtime-api-client/api';
import { mutation, query } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import styles from '../content.module.css';
import { keys } from '../keys.ts';
import { versionLine } from '../lib/articles.ts';
import { readWhole } from '../lib/lists.ts';
import { text } from '../texts/texts.ts';

interface VersionsProps {
  project: string;
  article: ContentArticle;
  onSaved: (article: ContentArticle) => unknown;
  /** Reads the article again. It settles once the article is there. */
  readAgain: () => Promise<unknown>;
}

/** The versions before the one on the page, read when a person opens the list. The first version has none before it. */
export function Versions(props: VersionsProps) {
  const [open, setOpen] = createSignal(false);
  let summary: HTMLElement | undefined;
  const versions = query(() => {
    const path = { id: props.project, articleId: props.article.id };
    return {
      key: keys.versions(props.project, props.article.id, props.article.revision),
      when: open(),
      read: (signal) => readWhole((page) => listContentArticleVersions({ path, query: page, signal })),
    };
  });
  const earlier = () => (versions.data() ?? []).filter((version) => version.revision < props.article.revision);
  const restore = mutation({
    run: (version: number) => {
      const path = { id: props.project, articleId: props.article.id };
      return restoreContentArticleVersion({ path, body: { version, revision: props.article.revision } });
    },
    onDone: (saved) => {
      // The list is read again, so the button a person pressed is gone.
      summary?.focus();
      return props.onSaved(saved);
    },
    onFailed: props.readAgain,
  });
  return (
    <Show when={props.article.revision > 1}>
      <details class={styles.more} onToggle={(event) => setOpen(event.currentTarget.open)}>
        <summary
          ref={(element) => {
            summary = element;
          }}
        >
          {text('versionsTitle')}
        </summary>
        <div class={styles.opened}>
          <ErrorMessage error={versions.error() ?? restore.error()} />
          <ForEditors>
            <p class={`muted ${styles.intro}`}>{text('versionsNote')}</p>
          </ForEditors>
          <Show when={versions.loading()}>
            <LoadingRows label={text('loadingVersions')} rows={2} />
          </Show>
          <ul class={styles.points}>
            <For each={earlier()}>
              {(version) => (
                <li>
                  <span class={styles.version}>
                    {versionLine(version)}
                    <ForEditors>
                      <button
                        type="button"
                        class="text-button"
                        disabled={restore.working()}
                        onClick={() => restore.start(version.revision)}
                      >
                        {text('bringBack', { version: version.revision })}
                      </button>
                    </ForEditors>
                  </span>
                </li>
              )}
            </For>
          </ul>
        </div>
      </details>
    </Show>
  );
}
