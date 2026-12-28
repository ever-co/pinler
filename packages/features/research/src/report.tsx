// SPDX-License-Identifier: Apache-2.0
import type { Observation, Recommendation } from '@ever-pinler/runtime-api-client/api';
import { createSignal } from 'solid-js';
import { Advice } from './advice.tsx';
import { Evidence } from './evidence.tsx';
import { findingPrefix, presentFragment } from './findings.ts';
import type { KeywordSource } from './rank-watch.tsx';
import styles from './research.module.css';

/** The longest list of recommendations that stays in sight beside the findings. */
const shortAdvice = 4;

/** A finding somebody kept the address of in the old app gets the address it has now, before the page goes to it. */
function followOldAddress() {
  const { hash } = window.location;
  const present = presentFragment(hash);
  if (present !== hash) window.history.replaceState(window.history.state, '', present);
}

/** What was found and what to do about it, side by side. A mark of a recommendation leads to the finding behind it. */
export function Report(props: {
  observations: readonly Observation[];
  recommendations: readonly Recommendation[];
  fileName: string;
  /** What the ids of the findings start with, when a page has more than one report. */
  of?: string;
  /** Inside a panel of its own, where its parts are no panels. */
  inside?: boolean;
  /** The run the findings are of. Its keywords can be followed. */
  source?: KeywordSource;
}) {
  const of = () => props.of ?? '';
  const part = () => (props.inside ? styles.part : 'panel');
  followOldAddress();
  const [followed, setFollowed] = createSignal(window.location.hash.startsWith(`#${findingPrefix(props.of)}`));
  return (
    <div class={styles.evidence} data-short={props.recommendations.length <= shortAdvice ? '' : undefined}>
      <Advice recommendations={props.recommendations} findings={props.observations.length} of={of()} class={part() ?? ''} onFollow={() => setFollowed(true)} />
      <Evidence
        observations={props.observations}
        fileName={props.fileName}
        of={of()}
        class={part() ?? ''}
        followed={followed()}
        onPick={() => setFollowed(false)}
        source={props.source}
      />
    </div>
  );
}
