// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { CopyButton, Dialog, ErrorMessage, NativeSelect } from '@ever-pinler/kit-ui';
import { getIssueFix, type IssueRow, listCrawlIssues } from '@ever-pinler/runtime-api-client/audits';
import { query } from '@ever-pinler/runtime-data';
import { safeUrl } from '@ever-pinler/runtime-strings';
import { useSearchParams } from '@solidjs/router';
import { createSignal, Show } from 'solid-js';
import styles from './audits.module.css';
import { CrawlLine, groups, nameOf, pathOf, readChosenCrawl, Severity } from './parts.tsx';
import { text } from './texts/texts.ts';

const pageSize = 50;

type Filters = {
  group?: string;
  severity?: string;
  change?: string;
  address?: string;
  crawl?: string;
};

function Filter(props: { label: string; value: string; every: string; values: readonly string[]; named: Parameters<typeof nameOf>[0]; onPick: (value: string) => void }) {
  const choices = () => [{ value: '', label: props.every }, ...props.values.map((value) => ({ value, label: nameOf(props.named, value) }))];
  return (
    <label>
      {props.label}
      <NativeSelect value={props.value} choices={choices()} onPick={props.onPick} />
    </label>
  );
}

/** Why an issue matters, what to do, and the same as a task for an agent. */
function Fix(props: { crawlId: string; issue: IssueRow; onClose: () => void }) {
  const fix = query(() => ({
    key: ['audits', 'fix', props.crawlId, props.issue.key],
    read: (signal) => getIssueFix({ path: { crawlId: props.crawlId }, query: { key: props.issue.key }, signal }),
  }));
  const address = () => safeUrl(props.issue.address);
  return (
    <Dialog title={props.issue.title ?? props.issue.rule} closeLabel={text('close')} open onOpenChange={(open) => !open && props.onClose()}>
      <div class={styles.fix}>
        <p class={styles.fixPlace}>
          <Severity severity={props.issue.severity} />
          <Show when={address()} fallback={<span>{props.issue.address}</span>}>
            {(href) => (
              <a href={href()} target="_blank" rel="noreferrer">
                {props.issue.address}
              </a>
            )}
          </Show>
        </p>
        <p class={styles.evidence}>{props.issue.evidence}</p>
        <ErrorMessage error={fix.error()} />
        <Show when={fix.data()}>
          {(found) => (
            <>
              <h3>{text('why')}</h3>
              <p>{found().why}</p>
              <h3>{text('fix')}</h3>
              <p>{found().fix}</p>
              <h3>{text('task')}</h3>
              <p class={styles.muted}>{text('taskNote')}</p>
              <pre class={styles.task}>{found().prompt}</pre>
              <div class="actions">
                <CopyButton label={text('copyTask')} text={found().prompt} />
              </div>
            </>
          )}
        </Show>
      </div>
    </Dialog>
  );
}

/** The issues of a crawl, errors first, filtered by group, severity and change, each with how to fix it. */
export default function Issues(props: SectionProps) {
  const [search, setSearch] = useSearchParams<Filters>();
  const chosen = readChosenCrawl(() => props.project.id);
  const [offset, setOffset] = createSignal(0);
  const [open, setOpen] = createSignal<IssueRow>();
  const filters = () => ({ group: search.group, severity: search.severity, change: search.change, address: search.address });
  const issues = query(() => ({
    key: ['audits', 'issues', chosen.crawl()?.id, filters(), offset()],
    read: (signal) =>
      listCrawlIssues({ path: { crawlId: chosen.crawl()?.id ?? '' }, query: { ...filters(), limit: pageSize, offset: offset() }, signal }),
    when: chosen.crawl() !== undefined,
    keepPrevious: true,
  }));
  function pick(name: keyof Filters, value: string) {
    setOffset(0);
    setSearch({ [name]: value || undefined });
  }
  const columns: Column<IssueRow>[] = [
    {
      id: 'rule',
      label: text('rule'),
      value: (issue) => issue.title ?? issue.rule,
      always: true,
      cell: (issue) => (
        <button type="button" class="text-button" onClick={() => setOpen(issue)} aria-haspopup="dialog">
          {issue.title ?? issue.rule}
        </button>
      ),
    },
    { id: 'severity', label: text('severity'), value: (issue) => nameOf('severity', issue.severity), kind: 'choice', cell: (issue) => <Severity severity={issue.severity} /> },
    { id: 'page', label: text('page'), value: (issue) => pathOf(issue.address), cell: (issue) => <span class={styles.address}>{pathOf(issue.address)}</span> },
    { id: 'evidence', label: text('evidence'), value: (issue) => issue.evidence, cell: (issue) => <span class={styles.evidence}>{issue.evidence}</span> },
    { id: 'group', label: text('group'), value: (issue) => nameOf('group', issue.group ?? ''), kind: 'choice', hidden: true },
    { id: 'change', label: text('change'), value: (issue) => nameOf('change', issue.change), kind: 'choice' },
  ];
  return (
    <div class={styles.page}>
      <ErrorMessage error={chosen.error() ?? issues.error()} />
      <Show when={chosen.crawl()}>{(crawl) => <CrawlLine crawl={crawl()} />}</Show>
      <div class={styles.filters}>
        <Filter label={text('group')} value={search.group ?? ''} every={text('everyGroup')} values={groups} named="group" onPick={(value) => pick('group', value)} />
        <Filter
          label={text('severity')}
          value={search.severity ?? ''}
          every={text('everySeverity')}
          values={['error', 'warning', 'notice']}
          named="severity"
          onPick={(value) => pick('severity', value)}
        />
        <Filter label={text('change')} value={search.change ?? ''} every={text('newAndOpen')} values={['new', 'open', 'fixed']} named="change" onPick={(value) => pick('change', value)} />
      </div>
      <Show when={search.address}>
        {(address) => (
          <p class={styles.crawlLine}>
            {text('onlyPage', { path: pathOf(address()) })}
            <button type="button" class="text-button" onClick={() => pick('address', '')}>
              {text('everyPage')}
            </button>
          </p>
        )}
      </Show>
      <DataTable
        label={text('issueList')}
        fileName="issues"
        rows={issues.data()?.items ?? []}
        columns={columns}
        rowId={(issue) => issue.key}
        loading={issues.loading() || chosen.loading()}
        empty={text('noneFound')}
        paging={{ offset: offset(), limit: pageSize, total: issues.data()?.total, reading: issues.previous(), onOffset: setOffset }}
      />
      <Show when={open()}>
        {(issue) => (
          <Show when={chosen.crawl()}>{(crawl) => <Fix crawlId={crawl().id} issue={issue()} onClose={() => setOpen(undefined)} />}</Show>
        )}
      </Show>
    </div>
  );
}
