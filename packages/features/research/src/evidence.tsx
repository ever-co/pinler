// SPDX-License-Identifier: Apache-2.0
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { NativeSelect, Source, useFragmentTarget } from '@ever-pinler/kit-ui';
import type { Observation } from '@ever-pinler/runtime-api-client/api';
import { createMemo, createSignal, For, Show } from 'solid-js';
import {
  citationOf,
  countOf,
  detailColumnsOf,
  type Finding,
  findingId,
  findingPrefix,
  findingsOf,
  type IndexKind,
  indexKindOf,
  isTable,
  type Pair,
  pairsOf,
  platformOf,
  wordsOf,
} from './findings.ts';
import { figureOf, kindName, labelOf, platformName } from './names.ts';
import { Pairs } from './pairs.tsx';
import { type KeywordSource, RankWatch } from './rank-watch.tsx';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

/** A value longer than this is a text to read under the label, not a figure beside it. */
const longestFigure = 40;
/** The detail columns a table opens with; the others wait in its picker. */
const openColumns = 2;

const isKeyword = ({ kind }: Observation) => kind === 'keyword' || kind === 'keyword-suggestion';

function valueOf(observation: Observation): string {
  const figure = figureOf(observation);
  return isKeyword(observation) ? text('searchVolume', { value: figure }) : figure;
}

function CitationText(props: { observation: Observation }) {
  const citation = () => citationOf(props.observation);
  const why = () => {
    const { passage, sourceNumber } = citation();
    if (sourceNumber !== undefined) return text('numberedSource', { number: sourceNumber });
    return passage ? text(`passage.${passage}`) : text('noPassage');
  };
  return (
    <>
      <p>
        <strong>{text(`relationship.${citation().relationship}`)}</strong>
        <Show when={citation().domain}>{(domain) => <> · {domain()}</>}</Show>
      </p>
      <p>{why()}</p>
      <For each={citation().quotes}>{(quote) => <blockquote>{quote}</blockquote>}</For>
      <Show when={citation().matching}>{(count) => <p>{text('morePassages', { shown: citation().quotes.length, count: count() })}</p>}</Show>
      <Show when={citation().excerpt}>{(excerpt) => <p>{text('excerpt', { value: excerpt() })}</p>}</Show>
    </>
  );
}

/** The figures of the supplier's index. A count it did not report reads as such, never as zero. */
function indexPairs({ value, details }: Observation, kind: IndexKind): Pair[] {
  const count = (found: unknown) => countOf(found) ?? text('unavailable');
  const asked = [
    { label: text('topic'), value: details?.keyword },
    { label: text('sourceDomain'), value: details?.target },
    { label: text('from'), value: details?.dateFrom },
    { label: text('through'), value: details?.dateTo },
    { label: text('location'), value: details?.location },
    { label: text('language'), value: details?.language },
  ].flatMap(({ label, value: found }) => (typeof found === 'string' || typeof found === 'number' ? [{ label, value: String(found) }] : []));
  const platform = platformOf(details);
  const last = platform ? [{ label: text('platform'), value: platformName(platform) }] : [];
  if (kind !== 'receipt') {
    return [{ label: text('mentions'), value: count(value) }, { label: text('aiVolume'), value: count(details?.aiSearchVolume) }, ...last];
  }
  return [{ label: text('supplierCalls'), value: count(value) }, { label: text('returnedRows'), value: count(details?.returnedRows) }, ...asked, ...last];
}

/** A keyword can be followed from its finding: where it ranks is then checked from the watchlist. */
interface Tracking {
  source: KeywordSource;
  /** The number of the keyword whose form is open. */
  open: number | undefined;
  onOpen: (number: number | undefined) => void;
}

const mayTrack = (observation: Observation) => isKeyword(observation) && observation.label.trim() !== '';

function TrackKeyword(props: { number: number; tracking: Tracking }) {
  const isOpen = () => props.tracking.open === props.number;
  return (
    <>
      <button type="button" class="text-button" aria-expanded={isOpen() ? 'true' : 'false'} onClick={() => props.tracking.onOpen(isOpen() ? undefined : props.number)}>
        {isOpen() ? text('cancelRankWatch') : text('trackKeyword')}
      </button>
      <Show when={isOpen()}>
        <RankWatch source={props.tracking.source} number={props.number} />
      </Show>
    </>
  );
}

function FindingRow(props: { finding: Finding; of: string; tracking?: Tracking }) {
  const observation = () => props.finding.observation;
  const index = () => indexKindOf(observation());
  const isCitation = () => observation().kind === 'citation';
  const isPlainValue = () => !isCitation() && index() === undefined;
  const isLong = () => valueOf(observation()).length > longestFigure;
  const details = () => pairsOf(observation().details);
  return (
    <li class={styles.finding} id={findingId(props.finding.number, props.of)} tabindex="-1">
      <span class={styles.number}>{props.finding.number}</span>
      <div class={styles.label}>
        <h3>{labelOf(observation())}</h3>
        <p class={styles.kind}>{kindName(observation())}</p>
      </div>
      <Show when={isPlainValue() && !isLong()}>
        <p class={styles.value}>{valueOf(observation())}</p>
      </Show>
      <div class={styles.body}>
        <Show when={isPlainValue() && isLong()}>
          <p class={styles.long}>{valueOf(observation())}</p>
        </Show>
        <Show when={isCitation()}>
          <CitationText observation={observation()} />
        </Show>
        <Show when={index()}>{(kind) => <Pairs pairs={indexPairs(observation(), kind())} />}</Show>
        <Source raw={observation().url} />
        <Show when={details().length > 0}>
          <details>
            <summary>{text('details')}</summary>
            <Pairs pairs={details()} />
          </details>
        </Show>
        <Show when={mayTrack(observation()) && props.tracking}>
          {(tracking) => <TrackKeyword number={props.finding.number} tracking={tracking()} />}
        </Show>
      </div>
    </li>
  );
}

function FindingTable(props: { findings: readonly Finding[]; fileName: string; onTrack?: (number: number) => void }) {
  const first = () => props.findings[0]?.observation;
  const valueLabel = () => {
    const observation = first();
    return observation && isKeyword(observation) ? text('volume') : text('value');
  };
  const trackColumn = (): Column<Finding>[] => {
    const { onTrack } = props;
    if (!onTrack || !props.findings.some(({ observation }) => mayTrack(observation))) return [];
    const cell = ({ number, observation }: Finding) => (
      <Show when={mayTrack(observation)}>
        <button type="button" class="text-button" aria-label={text('trackOf', { keyword: observation.label })} onClick={() => onTrack(number)}>
          {text('trackKeyword')}
        </button>
      </Show>
    );
    return [{ id: 'track', label: text('rankWatch'), value: () => undefined, cell, sortable: false, filterable: false }];
  };
  const columns = createMemo((): Column<Finding>[] => {
    const details = detailColumnsOf(props.findings);
    const open = new Set(details.filter(({ isSame }) => !isSame).slice(0, openColumns));
    return [
      { id: 'number', label: text('number'), value: ({ number }) => String(number), filterable: false },
      { id: 'label', label: text('observation'), value: ({ observation }) => labelOf(observation), always: true },
      {
        id: 'value',
        label: valueLabel(),
        value: ({ observation }) => observation.value,
        cell: ({ observation }) => figureOf(observation),
        kind: 'number',
      },
      ...details.map(
        (detail): Column<Finding> => ({
          id: `detail-${detail.member}`,
          label: wordsOf(detail.member),
          value: ({ observation }) => {
            const found = observation.details?.[detail.member];
            return typeof found === 'number' ? found : found?.toString();
          },
          kind: detail.isNumber ? 'number' : 'text',
          hidden: !open.has(detail),
        }),
      ),
      {
        id: 'source',
        label: text('source'),
        value: ({ observation }) => observation.url,
        cell: ({ observation }) => <Source raw={observation.url} />,
        hidden: props.findings.every(({ observation }) => !observation.url),
      },
      ...trackColumn(),
    ];
  });
  return (
    <DataTable
      label={text('observations')}
      fileName={props.fileName}
      rows={props.findings}
      columns={columns()}
      rowId={({ number }) => String(number)}
    />
  );
}

/**
 * What the run found, numbered as the recommendations name it. Findings of one kind that are all figures open as a
 * table to sort; a mark of a recommendation always leads to the list, where each finding stands in full.
 */
export function Evidence(props: {
  observations: readonly Observation[];
  fileName: string;
  /** What the ids of the findings start with. */
  of: string;
  class: string;
  followed: boolean;
  onPick: () => void;
  /** The run the findings are of. Its keywords can be followed. */
  source?: KeywordSource;
}) {
  const [kind, setKind] = createSignal('');
  const [asList, setAsList] = createSignal(false);
  const all = createMemo(() => findingsOf(props.observations));
  const kinds = createMemo(() => new Map(all().map(({ observation }) => [observation.kind, kindName(observation)])));
  const chosen = () => (props.followed ? '' : kind());
  const shown = createMemo(() => all().filter(({ observation }) => !chosen() || observation.kind === chosen()));
  const isOneKind = () => chosen() !== '' || kinds().size === 1;
  const mayBeTable = () => isOneKind() && isTable(shown());
  const asTable = () => mayBeTable() && !asList() && !props.followed;
  const [tracked, setTracked] = createSignal<number>();
  const tracking = (): Tracking | undefined => {
    const { source } = props;
    return source && { source, open: tracked(), onOpen: setTracked };
  };
  /** The form stands under its finding in the list, so a table turns into the list at that finding. */
  const trackInList = (number: number) => {
    setTracked(number);
    setAsList(true);
    requestAnimationFrame(() => {
      const finding = document.getElementById(findingId(number, props.of));
      finding?.scrollIntoView({ block: 'center' });
      finding?.focus({ preventScroll: true });
    });
  };
  const hasIndex = () => all().some(({ observation }) => indexKindOf(observation) !== undefined);
  useFragmentTarget(findingPrefix(props.of), () => props.observations);
  const pickKind = (next: string) => {
    props.onPick();
    setKind(next);
  };
  const turn = () => {
    const isListNow = !asTable();
    props.onPick();
    setAsList(!isListNow);
  };
  return (
    <section class={`${props.class} ${styles.found}`} aria-labelledby={`${props.of}found`}>
      <div class={styles.panelTitle}>
        <h2 id={`${props.of}found`}>{text('observations')}</h2>
        <span class="counter">{shown().length}</span>
        <Show when={mayBeTable()}>
          <button type="button" class="text-button" onClick={turn}>
            {asTable() ? text('asList') : text('asTable')}
          </button>
        </Show>
        <Show when={kinds().size > 1}>
          <label class={styles.filter}>
            {text('filterByType')}
            <NativeSelect
              value={chosen()}
              choices={[{ value: '', label: text('allTypes') }, ...[...kinds()].map(([value, label]) => ({ value, label }))]}
              onPick={pickKind}
            />
          </label>
        </Show>
      </div>
      <Show when={hasIndex()}>
        <p class={styles.muted}>{text('indexNote')}</p>
      </Show>
      <Show
        when={asTable()}
        fallback={
          <ol class={styles.list}>
            <For each={shown()}>{(finding) => <FindingRow finding={finding} of={props.of} tracking={tracking()} />}</For>
          </ol>
        }
      >
        <FindingTable findings={shown()} fileName={props.fileName} onTrack={props.source && trackInList} />
      </Show>
    </section>
  );
}
