// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { Empty, ErrorMessage, Icon, Link, Status } from '@ever-pinler/kit-ui';
import { listToolConnections, type ToolboxConnection } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { addressOf } from './addresses.ts';
import { timeOf } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './toolbox.module.css';

/** Whether the tools of a service can run, in a word and the colour of the kit. */
export function connectionState(connection: Pick<ToolboxConnection, 'connected' | 'canRun'>) {
  if (connection.canRun) return { status: 'completed', label: text('canRunNow') };
  if (connection.connected) return { status: 'failed', label: text('needsMore') };
  return { status: 'queued', label: text('notConnected') };
}

/** The services whose tools need something of the workspace, and whether each is connected. */
export default function Connections(props: SectionProps) {
  const connections = query(() => ({ key: ['toolbox', 'connections'], read: (signal) => listToolConnections({ signal }) }));
  return (
    <div class={styles.page}>
      <ErrorMessage error={connections.error()} />
      <section class="panel" aria-labelledby="connections-title">
        <h2 class={styles.heading} id="connections-title">
          {text('connections')}
        </h2>
        <p class={styles.muted}>{text('connectionsNote')}</p>
        <Show when={connections.data()}>
          {(found) => (
            <Show when={found().length > 0} fallback={<Empty title={text('noConnections')} />}>
              <ul class={styles.list}>
                <For each={found()}>
                  {(connection) => (
                    <li class={styles.connectionRow}>
                      <span class={styles.mark} aria-hidden="true">
                        <Icon name="plug" />
                      </span>
                      <div class={styles.rowText}>
                        <Link class="row-title" href={addressOf(props.base, 'connections', connection.service)}>
                          {connection.title}
                        </Link>
                        <span class={styles.meta}>
                          <Show when={connection.changedAt} fallback={text('neverSaved')}>
                            {(changed) => text('savedAt', { time: timeOf(changed()) })}
                          </Show>
                        </span>
                      </div>
                      <Status status={connectionState(connection).status} label={connectionState(connection).label} />
                    </li>
                  )}
                </For>
              </ul>
            </Show>
          )}
        </Show>
      </section>
    </div>
  );
}
