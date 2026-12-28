// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { Empty, ErrorMessage, Field, Icon, Link, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { type CitedDomainView, getVisibilitySources, listVisibilityCitedPages, markVisibilityDomain, type PartView } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { safeUrl } from '@ever-pinler/runtime-strings';
import { createSignal, For, Show } from 'solid-js';
import { PagesToAsk } from './asking.tsx';
import { Changes } from './changes.tsx';
import { Channels, Flow } from './channels.tsx';
import { Communities } from './communities.tsx';
import { createFilters } from './filters.tsx';
import { Gaps } from './gaps.tsx';
import { kindLabel } from './kinds.ts';
import { Notices } from './notices.tsx';
import { readingOf } from './readings.ts';
import { SettledSources } from './settled.tsx';
import { KindField, SourceKinds } from './source-kinds.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const exactPercent = new Intl.NumberFormat('en', { style: 'percent', maximumFractionDigits: 1 });
const tenth = new Intl.NumberFormat('en', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const signed = new Intl.NumberFormat('en', { signDisplay: 'exceptZero' });
const nobody = 'nobody';
const everyKind = '';

/** A part of all citations or answers: its share, what it is made of, and the period before; or why it has none. */
function Part(props: { label: string; part: PartView | null | undefined; of: string; none: string }) {
  return (
    <div class={styles.headline} role="group" aria-label={props.label}>
      <span class={styles.figureLabel}>{props.label}</span>
      <Show when={props.part} fallback={<><span class={styles.figureValue} data-few="true">—</span><span class={styles.figureLine}>{props.none}</span></>}>
        {(part) => (
          <>
            <strong class={styles.figureValue}>{exactPercent.format(part().value)}</strong>
            <span class={styles.figureLine}>{text('partOf', { part: numbers.format(part().part), whole: numbers.format(part().whole), of: props.of })}</span>
            <Show when={part().before !== null && part().before !== undefined}>
              <span class={styles.figureLine}>{text('partBefore', { share: exactPercent.format(part().before ?? 0) })}</span>
            </Show>
          </>
        )}
      </Show>
    </div>
  );
}

type Asked = ReturnType<ReturnType<typeof createFilters>['asked']>;

/** The pages of one domain, the most cited first. */
function Pages(props: { project: string; domain: string; asked: Asked }) {
  const found = query(() => ({
    key: ['visibility', 'cited-pages', props.project, props.domain, props.asked],
    read: (signal) => listVisibilityCitedPages({ path: { id: props.project, domain: props.domain }, query: props.asked, signal }),
  }));
  return (
    <>
      <ErrorMessage error={found.error()} />
      <Show when={found.data()} fallback={<Show when={!found.error()}><LoadingRows label={text('pagesLoading')} rows={2} /></Show>}>
        {(pages) => (
          <Show when={pages().pages.length > 0} fallback={<p class={styles.muted}>{text('pagesGone')}</p>}>
            <ol class={styles.citedPages}>
              <For each={pages().pages}>
                {(page) => (
                  <li>
                    <Show when={safeUrl(page.url)} fallback={page.title ?? page.url}>
                      {(url) => (
                        <a class="text-link" href={url()} target="_blank" rel="noopener noreferrer">
                          {page.title ?? page.url}
                        </a>
                      )}
                    </Show>
                    <span class={styles.muted}>{text('citedIn', { count: page.citations, number: numbers.format(page.citations), prompts: text('fromPrompts', { count: page.prompts, number: numbers.format(page.prompts) }) })}</span>
                    <Show when={page.reading}>{(reading) => <span class={styles.muted}>{readingOf(reading())}</span>}</Show>
                  </li>
                )}
              </For>
            </ol>
          </Show>
        )}
      </Show>
    </>
  );
}

/**
 * Whose domain it is, in the row that was opened: a project tracks up to 500 companies, too many to list in each row. A
 * pick counts at once, for the days that passed too.
 */
function Owner(props: { project: string; row: CitedDomainView; companies: readonly { id: string; name: string }[] }) {
  const cache = useCache();
  const [picked, setPicked] = createSignal<string>();
  const mark = mutation({
    run: (company: string) => markVisibilityDomain({ path: { id: props.project, domain: props.row.domain }, body: { companyId: company === nobody ? null : company } }),
    onDone: async () => {
      cache.invalidate(['visibility', 'gaps', props.project]);
      cache.invalidate(['visibility', 'to-ask', props.project]);
      cache.invalidate(['visibility', 'source-changes', props.project]);
      cache.invalidate(['visibility', 'brand', props.project]);
      cache.invalidate(['visibility', 'companies', props.project]);
      await cache.invalidate(['visibility', 'sources', props.project]);
      // From here the row says whose it is, also when a domain above it changes hands.
      setPicked(undefined);
    },
    // A refused pick goes back to what is saved.
    onFailed: () => setPicked(undefined),
  });
  return (
    <div class={styles.kindForm}>
      <Field label={text('ownerOf', { domain: props.row.domain })} help={text('ownerHelp')}>
        {(control) => (
          <NativeSelect
            id={control.id}
            describedBy={control.describedBy}
            value={picked() ?? props.row.companyId ?? nobody}
            disabled={mark.working()}
            choices={[{ value: nobody, label: text('ownerNobody') }, ...props.companies.map((company) => ({ value: company.id, label: company.name }))]}
            onPick={(company) => {
              setPicked(company);
              mark.start(company);
            }}
          />
        )}
      </Field>
      <ErrorMessage error={mark.error()} />
    </div>
  );
}

/** The kinds there are, and the picked one when the filters above left none of it. */
const kindsToPick = (kinds: readonly { kind: string }[], picked: string) => {
  const found = kinds.map((one) => one.kind);
  return picked && !found.includes(picked) ? [...found, picked] : found;
};

/** Which domains the answers cite, whose they are, and how much of it is the brand's own. */
export default function SourcesPage(props: SectionProps) {
  const id = () => props.project.id;
  const filters = createFilters(id);
  const [open, setOpen] = createSignal<string>();
  const [kind, setKind] = createSignal(everyKind);
  const sources = query(() => ({
    key: ['visibility', 'sources', id(), filters.asked(), kind()],
    read: (signal) => getVisibilitySources({ path: { id: id() }, query: { ...filters.asked(), kind: kind() || undefined }, signal }),
    keepPrevious: true,
  }));
  return (
    <div class={styles.page}>
      <Notices project={id()} base={props.base} open="cited-pages" />
      <p>
        <Link class="text-link" href={`${props.base}/visibility/searches`}>
          {text('toSearches')}
        </Link>
      </p>
      <filters.Bar />
      <ErrorMessage error={sources.error()} />
      <Show when={sources.data()} fallback={<Show when={!sources.error()}><LoadingRows label={text('figuresLoading')} rows={4} /></Show>}>
        {(found) => (
          <Show
            when={found().citations > 0}
            fallback={
              <Empty icon="book-open" title={text('noSourcesTitle')}>
                <p>{text(filters.narrowed() ? 'nothingMatchesNote' : 'noSourcesNote')}</p>
              </Empty>
            }
          >
            <section class={styles.figures} aria-label={text('sourcesFigures')} aria-busy={sources.previous() ? 'true' : undefined}>
              <Part label={text('ownShare')} part={found().ownShare} of={text('ofCitations')} none={text('noCitations')} />
              {/* The counted days stay when the answers behind them leave, so citations without an answer are old ones. */}
              <Part label={text('citedAnswers')} part={found().citedAnswers} of={text('ofCitingAnswers')} none={text('answersLeft')} />
            </section>
            <SourceKinds kinds={found().kinds} />
            <Channels project={id()} asked={filters.asked()} />
            <section class="panel" aria-labelledby="visibility-sources">
              <h2 id="visibility-sources" class={styles.heading}>
                {text('domainsTitle')}
              </h2>
              <label class={styles.chartChoice}>
                {text('kindShown')}
                <NativeSelect
                  value={kind()}
                  choices={[{ value: everyKind, label: text('everyKind') }, ...kindsToPick(found().kinds, kind()).map((one) => ({ value: one, label: kindLabel(one) }))]}
                  onPick={setKind}
                />
              </label>
              <Show when={found().domains.length === 0}>
                <p class={styles.muted}>{text('noneOfKind')}</p>
              </Show>
              <Show when={found().allDomains > found().domains.length}>
                <p class={styles.hint}>{text('domainsShown', { shown: numbers.format(found().domains.length), all: numbers.format(found().allDomains) })}</p>
              </Show>
              <div class={styles.tableBox}>
                <table class={[styles.slots, styles.stacks, styles.domains]}>
                  <caption class={styles.offscreen}>{text('domainList')}</caption>
                  <thead>
                    <tr>
                      <th scope="col">{text('column.domain')}</th>
                      <th scope="col">{text('column.owner')}</th>
                      <th scope="col">{text('column.kind')}</th>
                      <th scope="col" class={styles.amount}>{text('column.citations')}</th>
                      <th scope="col" class={styles.amount}>{text('column.share')}</th>
                      <th scope="col" class={styles.amount}>{text('column.change')}</th>
                      <th scope="col" class={styles.amount}>{text('column.prompts')}</th>
                      <th scope="col" class={styles.amount}>{text('column.place')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    <For each={found().domains} keyed={(row) => row.domain}>
                      {(row) => (
                        <>
                          <tr data-own={row().own ? 'true' : undefined}>
                            <th scope="row">
                              <button type="button" class={styles.openRow} aria-expanded={open() === row().domain ? 'true' : 'false'} onClick={() => setOpen(open() === row().domain ? undefined : row().domain)}>
                                <Icon name="chevron-right" />
                                {row().domain}
                              </button>
                            </th>
                            <td data-label={text('column.owner')}>{row().company ?? text('ownerNobody')}</td>
                            <td data-label={text('column.kind')}>{kindLabel(row().kind)}</td>
                            <td class={styles.amount} data-label={text('column.citations')}>{numbers.format(row().citations)}</td>
                            <td class={styles.amount} data-label={text('column.share')}>{exactPercent.format(row().share)}</td>
                            <td class={styles.amount} data-label={text('column.change')}>{signed.format(row().citations - row().before)}</td>
                            <td class={styles.amount} data-label={text('column.prompts')}>{numbers.format(row().prompts)}</td>
                            <td class={styles.amount} data-label={text('column.place')}>{row().place ? tenth.format(row().place ?? 0) : '—'}</td>
                          </tr>
                          <Show when={open() === row().domain}>
                            <tr class={styles.under}>
                              <td colspan={8}>
                                <Pages project={id()} domain={row().domain} asked={filters.asked()} />
                                <Flow project={id()} domain={row().domain} asked={filters.asked()} titles={filters.titles()} />
                                <Owner project={id()} row={row()} companies={found().owners} />
                                <KindField project={id()} row={row()} />
                              </td>
                            </tr>
                          </Show>
                        </>
                      )}
                    </For>
                  </tbody>
                </table>
              </div>
            </section>
            <Communities project={id()} asked={filters.asked()} />
            <Gaps project={id()} asked={filters.asked()} />
            <PagesToAsk project={id()} base={props.base} asked={filters.asked()} />
            <Changes project={id()} asked={filters.asked()} />
            <SettledSources project={id()} asked={filters.asked()} />
          </Show>
        )}
      </Show>
    </div>
  );
}
