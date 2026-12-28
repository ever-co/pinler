// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { ErrorMessage, Link, NativeSelect } from '@ever-pinler/kit-ui';
import { listCrawlPages, type PageRow } from '@ever-pinler/runtime-api-client/audits';
import { query } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { createSignal, Show } from 'solid-js';
import styles from './audits.module.css';
import { CrawlLine, nameOf, pathOf, readChosenCrawl } from './parts.tsx';
import { text } from './texts/texts.ts';

const pageSize = 50;
const outcomes = ['read', 'redirected', 'refused', 'not_html', 'leads_away', 'redirect_loop', 'too_many_redirects', 'broken_redirect', 'robots_refused', 'no_answer'];
const orders = ['place', 'slowest', 'fewestWords', 'fewestLinksIn', 'deepest'] as const;
type Order = (typeof orders)[number];

type Filters = {
  search?: string;
  outcome?: string;
  order?: string;
  crawl?: string;
};

const milliseconds = { maximumFractionDigits: 0 } as const;

/** Every page a crawl read, searched, filtered and sorted by the server, fifty at a time. */
export default function Pages(props: SectionProps) {
  const [search, setSearch] = useSearchParams<Filters>();
  const chosen = readChosenCrawl(() => props.project.id);
  const [offset, setOffset] = createSignal(0);
  const order = (): Order => orders.find((one) => one === search.order) ?? 'place';
  const filters = () => ({ search: search.search || undefined, outcome: search.outcome || undefined, order: order() });
  const pages = query(() => ({
    key: ['audits', 'pages', chosen.crawl()?.id, filters(), offset()],
    read: (signal) =>
      listCrawlPages({ path: { crawlId: chosen.crawl()?.id ?? '' }, query: { ...filters(), limit: pageSize, offset: offset() }, signal }),
    when: chosen.crawl() !== undefined,
    keepPrevious: true,
  }));
  function pick(name: keyof Filters, value: string) {
    setOffset(0);
    setSearch({ [name]: value || undefined });
  }
  const linkOf = (page: PageRow) => `${props.base}/audit-history/pages/${page.place}${chosen.search()}`;
  const columns: Column<PageRow>[] = [
    {
      id: 'address',
      label: text('address'),
      value: (page) => pathOf(page.address),
      always: true,
      cell: (page) => (
        <Link class="row-title" href={linkOf(page)}>
          {pathOf(page.address)}
        </Link>
      ),
    },
    { id: 'title', label: text('title'), value: (page) => page.title ?? '' },
    { id: 'status', label: text('status'), value: (page) => page.status ?? null, kind: 'number', numbers: { useGrouping: false } },
    { id: 'outcome', label: text('outcome'), value: (page) => nameOf('outcome', page.outcome), kind: 'choice' },
    { id: 'words', label: text('words'), value: (page) => page.words, kind: 'number' },
    { id: 'depth', label: text('depth'), value: (page) => page.depth ?? null, kind: 'number' },
    { id: 'linksIn', label: text('linksIn'), value: (page) => page.linksIn, kind: 'number' },
    { id: 'linksOut', label: text('linksOut'), value: (page) => page.linksOut, kind: 'number', hidden: true },
    { id: 'firstByte', label: text('firstByte'), value: (page) => page.firstByteMs ?? null, kind: 'number', numbers: milliseconds },
    { id: 'size', label: text('size'), value: (page) => (page.bytes === null || page.bytes === undefined ? null : Math.round(page.bytes / 1000)), kind: 'number', hidden: true },
  ];
  return (
    <div class={styles.page}>
      <ErrorMessage error={chosen.error() ?? pages.error()} />
      <Show when={chosen.crawl()}>{(crawl) => <CrawlLine crawl={crawl()} />}</Show>
      <form
        class={styles.filters}
        role="search"
        onSubmit={(event) => {
          event.preventDefault();
          pick('search', String(new FormData(event.currentTarget).get('search') ?? '').trim());
        }}
      >
        <label>
          {text('search')}
          <input name="search" type="search" placeholder={text('searchHint')} value={search.search ?? ''} />
        </label>
        <label>
          {text('outcome')}
          <NativeSelect
            value={search.outcome ?? ''}
            choices={[{ value: '', label: text('everyOutcome') }, ...outcomes.map((value) => ({ value, label: nameOf('outcome', value) }))]}
            onPick={(value) => pick('outcome', value)}
          />
        </label>
        <label>
          {text('order')}
          <NativeSelect value={order()} choices={orders.map((value) => ({ value, label: nameOf('order', value) }))} onPick={(value) => pick('order', value)} />
        </label>
      </form>
      <DataTable
        label={text('pageList')}
        fileName="pages"
        rows={pages.data()?.items ?? []}
        columns={columns}
        rowId={(page) => String(page.place)}
        loading={pages.loading() || chosen.loading()}
        empty={text('noPages')}
        paging={{ offset: offset(), limit: pageSize, total: pages.data()?.total, reading: pages.previous(), onOffset: setOffset }}
      />
    </div>
  );
}
