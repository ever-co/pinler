// SPDX-License-Identifier: Apache-2.0
import type { HomeBlockId, SectionProps } from '@ever-pinler/contract-feature';

/** The block that fails the first time it is drawn, as one with a mistake would. */
const broken: HomeBlockId = 'running';

/** A part of Home that says which one it is. */
export function blockOf(id: HomeBlockId) {
  let attempts = 0;
  return function Block(props: SectionProps) {
    attempts += 1;
    if (id === broken && attempts === 1) throw new Error('planted failure');
    return (
      <section class="panel" aria-label={`Block ${id}`}>
        <p>
          The block {id} of {props.project.name}
        </p>
      </section>
    );
  };
}
