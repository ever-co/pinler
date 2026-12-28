// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';

export default function Card(props: SectionProps) {
  return (
    <section class="panel" aria-label="Card">
      <p>A card of {props.project.name}</p>
      <label>
        Note
        <input name="note" />
      </label>
    </section>
  );
}
