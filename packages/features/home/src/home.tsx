// SPDX-License-Identifier: Apache-2.0
import { allows, type SectionProps } from '@ever-pinler/contract-feature';
import { Slot, useFrame } from '@ever-pinler/contract-feature/view';
import { Show } from 'solid-js';
import styles from './home.module.css';
import { text } from './texts/texts.ts';

/** The module behind the figures of a project. */
const figuresModule = 'overview';
/** The days a card looks back on when no figures stand above it whose period a person could choose. */
const usualDays = 30;

/** In place of the figures: why they are not there. The cards of the other features stand on their own. */
function WithoutFigures(props: SectionProps) {
  const frame = useFrame();
  const isOff = () => frame.boot().modulesOff.includes(figuresModule);
  return (
    <>
      <p class={styles.missing}>{isOff() ? text('figuresOff') : text('noFigures')}</p>
      <Slot name="overviewCards" given={{ project: props.project, base: props.base, days: usualDays }} />
    </>
  );
}

/** What features have to say about a project, in the order of the contract. Each block loads alone and fails alone. */
export default function Home(props: SectionProps) {
  const frame = useFrame();
  const hasFigures = () =>
    frame.features().homeBlocks.some(({ entry }) => entry.id === 'figures' && allows(entry.when, frame.viewer()));
  return (
    <div class={styles.page}>
      <Slot name="homeBlocks" given={{ project: props.project, base: props.base }} />
      <Show when={!hasFigures()}>
        <WithoutFigures project={props.project} base={props.base} />
      </Show>
    </div>
  );
}
