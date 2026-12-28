// SPDX-License-Identifier: Apache-2.0
// The roles of a demo installation. The boot document names them; what each one does and how often its data is
// replaced come from `GET /v1/demo`, and the list stays usable without them.
import { Icon } from '@ever-pinler/kit-ui';
import { demoRoles } from '@ever-pinler/runtime-api-client/api';
import type { DemoRole } from '@ever-pinler/runtime-web-client';
import { createMemo, For, Loading, Show } from 'solid-js';
import styles from './identity.module.css';
import { text } from './texts/texts.ts';

interface Offer {
  resetHours?: number;
  descriptions: ReadonlyMap<string, string>;
}

const nothingMore: Offer = { descriptions: new Map() };

async function readOffer(): Promise<Offer> {
  try {
    const offer = await demoRoles();
    const descriptions = new Map(offer.roles.map((role) => [role.id, role.description]));
    return { resetHours: offer.resetHours, descriptions };
  } catch {
    return nothingMore;
  }
}

export interface DemoRolesProps {
  roles: readonly DemoRole[];
  busy: boolean;
  onOpen: (role: string) => void;
}

/** The sentence about invented data and one button per role. */
export function DemoRoles(props: DemoRolesProps) {
  return (
    <Loading fallback={<RoleList {...props} offer={nothingMore} />}>
      <DescribedRoles {...props} />
    </Loading>
  );
}

function DescribedRoles(props: DemoRolesProps) {
  const offer = createMemo(readOffer);
  return <RoleList {...props} offer={offer()} />;
}

function RoleList(props: DemoRolesProps & { offer: Offer }) {
  return (
    <>
      <Show when={props.offer.resetHours}>
        {(hours) => <p>{text('demoHint', { hours: hours() })}</p>}
      </Show>
      <div class={styles.roles}>
        <For each={props.roles}>
          {(role) => (
            <button type="button" class={styles.role} disabled={props.busy} onClick={() => props.onOpen(role.id)}>
              <span class={styles.roleName}>
                {role.label}
                <Icon name="arrow-right" />
              </span>
              <Show when={props.offer.descriptions.get(role.id)}>
                {(description) => <span class={styles.roleText}>{description()}</span>}
              </Show>
            </button>
          )}
        </For>
      </div>
    </>
  );
}
