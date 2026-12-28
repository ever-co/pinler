// SPDX-License-Identifier: Apache-2.0
import type { ContentArticle } from '@ever-pinler/runtime-api-client/api';
import styles from '../content.module.css';
import { text } from '../texts/texts.ts';

/** The text of an article as it was written. A long one scrolls in its place, also with the keys. */
export function ArticleText(props: { article: Pick<ContentArticle, 'markdown' | 'revision'> }) {
  return (
    <section class={`${styles.text} ${styles.sheet}`} aria-label={text('textOf', { version: props.article.revision })} tabindex={0}>
      {props.article.markdown}
    </section>
  );
}
