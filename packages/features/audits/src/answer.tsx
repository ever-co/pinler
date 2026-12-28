// SPDX-License-Identifier: Apache-2.0
import type { OwnAnswerProps } from '@ever-pinler/contract-feature';
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { type AuditSummary, listAuditHistory } from '@ever-pinler/runtime-api-client/audits';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { momentOf, nameOf } from './parts.tsx';
import { text } from './texts/texts.ts';

const mostNamed = 4;

function factsOf(audit: AuditSummary): string {
  const { inspected, findings } = audit;
  const pages = typeof inspected === 'number' ? text('pagesInspected', { count: inspected }) : text('noPageCount');
  const found = typeof findings === 'number' ? text('findingsCounted', { count: findings }) : text('noFindingCount');
  return [nameOf('run', audit.status), nameOf('coverage', audit.coverage), pages, found].join(' · ');
}

/** The newest audits of a project, what each read and how much it found. */
export default function RecentAudits(props: OwnAnswerProps) {
  const history = query(() => ({
    key: ['audits', 'history', props.project.id, 'newest', mostNamed],
    read: (signal) => listAuditHistory({ path: { id: props.project.id }, query: { limit: mostNamed }, signal }),
  }));
  return (
    <>
      <ErrorMessage error={history.error()} />
      <Show when={history.loading()}>
        <p role="status">{text('readingAudits')}</p>
      </Show>
      <Show when={history.data()}>
        {(found) => (
          <>
            <Show when={found().items.length > 0} fallback={<p>{text('noSavedAudits')}</p>}>
              <ul>
                <For each={found().items} keyed={(audit) => audit.id}>
                  {(audit) => (
                    <li>
                      <Link
                        class="row-title"
                        href={`${props.base}/audit-history?crawl=${encodeURIComponent(audit().id)}`}
                        onClick={() => props.onFollow()}
                      >
                        {[momentOf(audit().createdAt), audit().scope.startUrl].filter(Boolean).join(' · ')}
                      </Link>
                      <small>{factsOf(audit())}</small>
                    </li>
                  )}
                </For>
              </ul>
            </Show>
            <Link class="text-link" href={`${props.base}/audit-history/history`} onClick={() => props.onFollow()}>
              {text('openAuditHistory')}
            </Link>
          </>
        )}
      </Show>
    </>
  );
}
