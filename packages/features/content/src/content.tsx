// SPDX-License-Identifier: Apache-2.0
// The section "Content" of a project: its panels stand in the order of the work, from what the articles cover to the
// articles themselves.
import type { SectionProps } from '@ever-pinler/contract-feature';
import { type ContentQueue, getContentQueue } from '@ever-pinler/runtime-api-client/api';
import { query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { Articles } from './articles/articles-panel.tsx';
import styles from './content.module.css';
import { keys } from './keys.ts';
import { readQueue } from './lib/lists.ts';
import { beingWritten, finishedWriting, whileWriting } from './lib/writing.ts';
import { Counts } from './plan/counts.tsx';
import { Queue } from './plan/queue-panel.tsx';
import { Settings } from './plan/settings-panel.tsx';
import { Suggestions } from './plan/suggestions-panel.tsx';

function planQuery(project: () => string) {
  const cache = useCache();
  async function read(id: string, signal: AbortSignal) {
    const key = keys.queue(id);
    const before = cache.peek<ContentQueue>(key);
    const next = await readQueue((page) => getContentQueue({ path: { id }, query: page, signal }));
    // A headline that stopped being written left a draft, or a failure, behind.
    if (finishedWriting(before, next)) void cache.invalidate(keys.articles(id));
    return next;
  }
  return query(() => {
    const id = project();
    return {
      key: keys.queue(id),
      read: (signal) => read(id, signal),
      poll: (queue) => (beingWritten(queue).length > 0 ? whileWriting : false),
    };
  });
}

export default function Content(props: SectionProps) {
  const project = () => props.project.id;
  const queue = planQuery(project);
  // One article is open at a time. One that was just handed in opens as well, and the focus goes there.
  const [open, setOpen] = createSignal<string>();
  const [landed, setLanded] = createSignal<string>();
  function goOnWith(article: string) {
    setLanded(article);
    setOpen(article);
  }
  return (
    <div class={styles.page}>
      <Settings project={project()} />
      <Show when={queue.data()}>{(plan) => <Counts counts={plan().counts} />}</Show>
      <Suggestions project={project()} base={props.base} />
      <Queue project={project()} base={props.base} queue={queue} onArticle={goOnWith} />
      <Articles project={project()} base={props.base} open={open()} landed={landed()} onOpen={setOpen} />
    </div>
  );
}
