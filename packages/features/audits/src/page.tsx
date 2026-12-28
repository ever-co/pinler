// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import {
  getCrawlPage,
  type IssueRow,
  type LinkIdea,
  type LinkRow,
  listInternalLinkIdeas,
  type PageRow,
} from '@ever-pinler/runtime-api-client/audits';
import { query } from '@ever-pinler/runtime-data';
import { safeUrl } from '@ever-pinler/runtime-strings';
import { useParams } from '@solidjs/router';
import { createUniqueId, For, Show } from 'solid-js';
import styles from './audits.module.css';
import { countOf, nameOf, pathOf, readChosenCrawl, Severity } from './parts.tsx';
import { text } from './texts/texts.ts';

function Facts(props: { page: PageRow }) {
  const facts = () => [
    { label: text('status'), value: props.page.status === null || props.page.status === undefined ? '' : String(props.page.status) },
    { label: text('outcome'), value: nameOf('outcome', props.page.outcome) },
    { label: text('words'), value: countOf(props.page.words) },
    { label: text('depth'), value: props.page.depth === null || props.page.depth === undefined ? '' : countOf(props.page.depth) },
    { label: text('linksIn'), value: countOf(props.page.linksIn) },
    { label: text('linksOut'), value: countOf(props.page.linksOut) },
    { label: text('firstByte'), value: props.page.firstByteMs === null || props.page.firstByteMs === undefined ? '' : text('milliseconds', { count: countOf(props.page.firstByteMs) }) },
    { label: text('size'), value: props.page.bytes === null || props.page.bytes === undefined ? '' : text('kilobytes', { count: countOf(Math.round(props.page.bytes / 1000)) }) },
  ];
  return (
    <dl class={`metadata ${styles.facts}`}>
      <For each={facts()}>
        {(fact) => (
          <div>
            <dt>{fact.label}</dt>
            <dd>{fact.value}</dd>
          </div>
        )}
      </For>
    </dl>
  );
}

function Issues(props: { issues: readonly IssueRow[]; base: string; search: string; address: string }) {
  const issuesHere = () => {
    const search = new URLSearchParams(props.search);
    search.set('address', props.address);
    return `${props.base}/audit-history/issues?${search}`;
  };
  return (
    <section class="panel">
      <h2 class={styles.heading}>{text('pageIssues')}</h2>
      <Show when={props.issues.length > 0} fallback={<p class={styles.muted}>{text('noPageIssues')}</p>}>
        <ul class={styles.issueList}>
          <For each={props.issues}>
            {(issue) => (
              <li>
                <Severity severity={issue.severity} />
                <div>
                  <p>{issue.title ?? issue.rule}</p>
                  <p class={styles.evidence}>{issue.evidence}</p>
                </div>
              </li>
            )}
          </For>
        </ul>
        <div class="actions">
          <Link class="text-link" href={issuesHere()}>
            {text('howToFix')}
          </Link>
        </div>
      </Show>
    </section>
  );
}

function Links(props: { title: string; links: readonly LinkRow[] }) {
  return (
    <section class="panel">
      <h2 class={styles.heading}>{props.title}</h2>
      <Show when={props.links.length > 0} fallback={<p class={styles.muted}>{text('noLinks')}</p>}>
        <table class={styles.links} aria-label={props.title}>
            <thead>
              <tr>
                <th scope="col">{text('address')}</th>
                <th scope="col">{text('anchor')}</th>
                <th scope="col">{text('where')}</th>
              </tr>
            </thead>
            <tbody>
              <For each={props.links}>
                {(link) => (
                  <tr>
                    <th scope="row" class={styles.address}>
                      {link.inside ? pathOf(link.address) : link.address}
                    </th>
                    <td>{link.anchor}</td>
                    <td class={styles.muted}>
                      {[nameOf('place', link.place), link.inside ? '' : text('away'), link.nofollow ? text('nofollow') : ''].filter(Boolean).join(', ')}
                    </td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
      </Show>
    </section>
  );
}

/** The ideas on one side of a page: the pages that could link to it, or the pages it could link to. */
function IdeaTable(props: { title: string; ideas: readonly LinkIdea[]; other: (idea: LinkIdea) => string; href: (address: string) => string }) {
  return (
    <Show when={props.ideas.length > 0}>
      <h3 class={styles.subheading}>{props.title}</h3>
      <table class={`${styles.links} ${styles.ideas}`} aria-label={props.title}>
        <thead>
          <tr>
            <th scope="col">{text('address')}</th>
            <th scope="col">{text('sharedWords')}</th>
          </tr>
        </thead>
        <tbody>
          <For each={props.ideas}>
            {(idea) => (
              <tr>
                <th scope="row" class={styles.address}>
                  <Link href={props.href(props.other(idea))}>
                    {pathOf(props.other(idea))}
                  </Link>
                </th>
                <td>{idea.shared.join(', ')}</td>
              </tr>
            )}
          </For>
        </tbody>
      </table>
    </Show>
  );
}

/** Ideas for links within the site that name this page, on either side. */
function LinkIdeas(props: { crawlId: string; address: string; base: string; search: string }) {
  const headingId = createUniqueId();
  const linkingHere = query(() => ({
    key: ['audits', 'link-ideas', props.crawlId, 'to', props.address],
    read: (signal) => listInternalLinkIdeas({ path: { crawlId: props.crawlId }, query: { to: props.address }, signal }),
  }));
  const linkingFrom = query(() => ({
    key: ['audits', 'link-ideas', props.crawlId, 'from', props.address],
    read: (signal) => listInternalLinkIdeas({ path: { crawlId: props.crawlId }, query: { from: props.address }, signal }),
  }));
  const here = () => linkingHere.data() ?? [];
  const from = () => linkingFrom.data() ?? [];
  const isRead = () => linkingHere.data() !== undefined && linkingFrom.data() !== undefined;
  const isEmpty = () => isRead() && here().length === 0 && from().length === 0;
  const pageHref = (address: string) => {
    const search = new URLSearchParams(props.search);
    search.set('search', address);
    return `${props.base}/audit-history/pages?${search}`;
  };
  return (
    <section class="panel" aria-labelledby={headingId}>
      <h2 id={headingId} class={styles.heading}>
        {text('linkIdeas')}
      </h2>
      <p class={styles.muted}>{text('linkIdeasNote')}</p>
      <ErrorMessage error={linkingHere.error() ?? linkingFrom.error()} />
      <Show when={isEmpty()}>
        <p class={styles.muted}>{text('noLinkIdeas')}</p>
      </Show>
      <IdeaTable title={text('couldLinkHere')} ideas={here()} other={(idea) => idea.from} href={pageHref} />
      <IdeaTable title={text('couldLinkTo')} ideas={from()} other={(idea) => idea.to} href={pageHref} />
    </section>
  );
}

/** One page of a crawl: what it answered, its issues, where its links go, which pages link to it and could. */
export default function Page(props: SectionProps) {
  const params = useParams<{ place: string }>();
  const chosen = readChosenCrawl(() => props.project.id);
  const detail = query(() => ({
    key: ['audits', 'page', chosen.crawl()?.id, params.place],
    read: (signal) => getCrawlPage({ path: { crawlId: chosen.crawl()?.id ?? '', place: Number(params.place) }, signal }),
    when: chosen.crawl() !== undefined,
  }));
  const address = () => safeUrl(detail.data()?.page.address);
  return (
    <div class={styles.page}>
      <ErrorMessage error={chosen.error() ?? detail.error()} />
      <Show when={detail.data()}>
        {(found) => (
          <>
            <section class={styles.pageHead}>
              <h2>{found().page.title ?? text('untitled')}</h2>
              <p class={styles.address}>
                <Show when={address()} fallback={found().page.address}>
                  {(href) => (
                    <a href={href()} target="_blank" rel="noreferrer">
                      {found().page.address}
                    </a>
                  )}
                </Show>
              </p>
              <Show when={found().page.asked !== found().page.address}>
                <p class={styles.muted}>{text('asked', { address: found().page.asked })}</p>
              </Show>
              <Facts page={found().page} />
            </section>
            <Issues issues={found().issues} base={props.base} search={chosen.search()} address={found().page.address} />
            <Links title={text('linksOutTitle')} links={found().linksOut} />
            <Links title={text('linksInTitle')} links={found().linksIn} />
            <Show when={chosen.crawl()?.id} keyed>
              {(crawlId) => <LinkIdeas crawlId={crawlId} address={found().page.address} base={props.base} search={chosen.search()} />}
            </Show>
            <Link class="text-link" href={`${props.base}/audit-history/pages${chosen.search()}`}>
              {text('allPages')}
            </Link>
          </>
        )}
      </Show>
    </div>
  );
}
