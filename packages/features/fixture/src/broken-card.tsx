// SPDX-License-Identifier: Apache-2.0
let attempts = 0;

/** Fails the first time it is drawn, as a card with a mistake would. */
export default function BrokenCard() {
  attempts += 1;
  if (attempts === 1) throw new Error('planted failure');
  return (
    <section class="panel" aria-label="Repaired card">
      <p>Drawn at the second try</p>
    </section>
  );
}
