// SPDX-License-Identifier: Apache-2.0
import { useFrame } from '@ever-pinler/contract-feature/view';
import { ProviderSections } from './providers.tsx';

export default function Page() {
  const frame = useFrame();
  return (
    <>
      <section class="panel" aria-label="Page">
        <p data-testid="project">{frame.project()?.name ?? 'no project'}</p>
        <p data-testid="credential">{frame.viewer().credential}</p>
        <button type="button" onClick={() => void frame.refresh()}>
          Read the session again
        </button>
      </section>
      <ProviderSections />
    </>
  );
}
