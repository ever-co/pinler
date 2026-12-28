// SPDX-License-Identifier: Apache-2.0
// A shared page as a module brings one: the token after `#`, read with the helper of shared pages.
import { type ReadShared, SharedPage } from '@ever-pinler/contract-feature/view';
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { query } from '@ever-pinler/runtime-data';
import { useParams } from '@solidjs/router';
import { Show } from 'solid-js';

interface Shared {
  title: string;
}

function Content(props: { id: string; read: ReadShared }) {
  const shared = query(() => ({
    key: ['fixture-shared', props.id],
    read: (signal) => props.read<Shared>(`/api/fixture/shared/${props.id}`, signal),
  }));
  return (
    <>
      <ErrorMessage error={shared.error()} />
      <Show when={shared.pending()}>
        <p role="status">Opening the shared page…</p>
      </Show>
      <Show when={shared.data()}>{(data) => <p data-testid="shared">{data().title}</p>}</Show>
    </>
  );
}

export default function SharedFixture() {
  const params = useParams<{ id: string }>();
  return (
    <main id="content" class="center-page">
      <h1>A shared page</h1>
      <SharedPage shape={/^share_[a-z0-9]{8}$/} refused={<p role="alert">Open the complete link you were given.</p>}>
        {(read) => <Content id={params.id} read={read} />}
      </SharedPage>
    </main>
  );
}
