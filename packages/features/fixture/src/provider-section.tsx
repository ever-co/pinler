// SPDX-License-Identifier: Apache-2.0
import { useFrame } from '@ever-pinler/contract-feature/view';

/** What a feature adds to the providers page, as the writing models of content do. */
export default function ProviderSection() {
  const frame = useFrame();
  return (
    <section class="panel" aria-label="Provider section">
      <p>A section of the providers page</p>
      <p data-testid="provider-project">{frame.project()?.name ?? 'no project'}</p>
    </section>
  );
}
