// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ErrorMessage, Link, LoadingRows } from '@ever-pinler/kit-ui';
import { type AnswerView, getVisibilityAnswer, listVisibilityEngines, type RulingView } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { safeUrl } from '@ever-pinler/runtime-strings';
import { useParams } from '@solidjs/router';
import { For, Show } from 'solid-js';
import { Told } from './answers.tsx';
import { Comments } from './comments.tsx';
import { marketName } from './forms.tsx';
import { WideTable } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const time = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short' });

type Piece = { text: string; marked: boolean };

/** The text cut at the passage about the brand. The places count characters, not the units of a JavaScript text. */
export function pieces(answer: string, own: Pick<RulingView, 'passageStart' | 'passageEnd'> | undefined): Piece[] {
  const letters = Array.from(answer);
  const start = own?.passageStart ?? 0;
  const end = own?.passageEnd ?? 0;
  if (start >= end || end > letters.length) return [{ text: answer, marked: false }];
  return [
    { text: letters.slice(0, start).join(''), marked: false },
    { text: letters.slice(start, end).join(''), marked: true },
    { text: letters.slice(end).join(''), marked: false },
  ].filter((piece) => piece.text !== '');
}

const states = ['named', 'not_named', 'other_meaning', 'other_company', 'knows_nothing', 'unjudged'] as const;

function stateName(state: string) {
  const known = states.find((one) => one === state);
  return known ? text(`ruled.${known}`) : state;
}

/** What the answer does with every tracked company. */
function Rulings(props: { rulings: readonly RulingView[] }) {
  return (
    <section class="panel" aria-labelledby="answer-companies">
      <h2 id="answer-companies" class={styles.heading}>
        {text('rulingsTitle')}
      </h2>
      <WideTable label={text('rulingsTitle')}>
        <table class={styles.slots}>
          <caption class={styles.offscreen}>{text('rulingsTitle')}</caption>
          <thead>
            <tr>
              <th scope="col">{text('company')}</th>
              <th scope="col">{text('ruling')}</th>
              <th scope="col" class={styles.amount}>{text('measure.position')}</th>
              <th scope="col" class={styles.searches}>{text('toneOfAnswer')}</th>
              <th scope="col">{text('recommended')}</th>
            </tr>
          </thead>
          <tbody>
            <For each={props.rulings}>
              {(ruling) => (
                <tr data-own={ruling.own ? 'true' : undefined}>
                  <th scope="row">{ruling.company}</th>
                  <td>{stateName(ruling.state)}</td>
                  <td class={styles.amount}>{ruling.position ?? '—'}</td>
                  <td class={styles.searches}>{ruling.tone ? text(`toneIs.${ruling.tone}`) : '—'}</td>
                  <td>{ruling.recommended ? text('yes') : '—'}</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </WideTable>
    </section>
  );
}

/** The searches the engine ran and the pages it cites. */
function Behind(props: { answer: AnswerView }) {
  return (
    <section class="panel" aria-labelledby="answer-behind">
      <h2 id="answer-behind" class={styles.heading}>
        {text('behindTitle')}
      </h2>
      <h3 class={styles.subheading}>{text('searchesTitle')}</h3>
      <Show when={props.answer.searches.length > 0} fallback={<p class={styles.muted}>{text(props.answer.searchesState === 'shown' ? 'noSearches' : 'searchesHidden')}</p>}>
        <ul class={styles.behind}>
          <For each={props.answer.searches}>{(search) => <li>{search}</li>}</For>
        </ul>
      </Show>
      <h3 class={styles.subheading}>{text('sourcesTitle')}</h3>
      <Show when={props.answer.sources.length > 0} fallback={<p class={styles.muted}>{text('noCitedPages')}</p>}>
        <ol class={styles.behind}>
          <For each={props.answer.sources}>
            {(source) => (
              <li>
                <Show when={safeUrl(source.url)} fallback={source.title || source.url}>
                  {(url) => (
                    <a href={url()} target="_blank" rel="noreferrer nofollow">
                      {source.title || source.url}
                    </a>
                  )}
                </Show>
                <span class={styles.muted}> · {source.domain}</span>
              </li>
            )}
          </For>
        </ol>
      </Show>
    </section>
  );
}

/** One answer as it came, the passage about the brand marked, with what the judge ruled and what stood behind it. */
export default function AnswerPage(props: SectionProps) {
  const params = useParams<{ answer: string }>();
  const id = () => params.answer ?? '';
  const found = query(() => ({
    key: ['visibility', 'answer', props.project.id, id()],
    read: (signal) => getVisibilityAnswer({ path: { id: props.project.id, answer: id() }, signal }),
  }));
  const engines = query(() => ({ key: ['visibility', 'engines', props.project.id], read: (signal) => listVisibilityEngines({ path: { id: props.project.id }, signal }) }));
  const engine = (route: string) => engines.data()?.engines.find((one) => one.route === route)?.title ?? route;
  const own = (answer: AnswerView) => answer.rulings.find((ruling) => ruling.own);
  const told = (answer: AnswerView) => ({ told: answer.told, tone: own(answer)?.tone, position: own(answer)?.position, recommended: own(answer)?.recommended ?? false });
  return (
    <div class={styles.page}>
      <p>
        <Link href={`${props.base}/visibility/answers`} class="text-link">
          {text('backToAnswers')}
        </Link>
      </p>
      <ErrorMessage error={found.error()} />
      <Show when={found.data()} fallback={<Show when={!found.error()}><LoadingRows label={text('answerLoading')} /></Show>}>
        {(answer) => (
          <>
            <section class="panel" aria-labelledby="answer-text">
              <h2 id="answer-text" class={styles.heading}>
                {answer().prompt}
              </h2>
              <p class={styles.muted}>
                {engine(answer().route)}
                <Show when={answer().model}> ({answer().model})</Show> · {marketName(answer())} ·{' '}
                <time datetime={answer().askedAt}>{time.format(new Date(answer().askedAt))}</time>
              </p>
              <p>
                <Told answer={told(answer())} />
              </p>
              <div class={styles.answerText} lang={answer().language}>
                <For each={pieces(answer().text, own(answer()))}>{(piece) => (piece.marked ? <mark>{piece.text}</mark> : <>{piece.text}</>)}</For>
              </div>
            </section>
            <Rulings rulings={answer().rulings} />
            <Behind answer={answer()} />
            <Comments project={props.project.id} subject={{ kind: 'answer', id: answer().id }} />
          </>
        )}
      </Show>
    </div>
  );
}
